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

//! Standalone existing-C array-bounds refinement auditor (`c.array.refinement.v1`).
//!
//! Tracks fixed-size C array declarations (`T arr[N]`, including `#define`
//! integer extents), narrows integer index variables through type bounds,
//! `for`-loop bounds, `if` / early-return guards, `sizeof(arr)` idioms,
//! bitmasks (`& M`), and modulo (`% K`), and delegates every subscript check to
//! the Lean-verified [`qcore_core::array_refinement::IndexRefinement::check_bounds`]
//! kernel (`proof/QCore/ArrayRefinement.lean`).
//!
//! Fail-closed (`Safe < Unknown < Unsafe`):
//! - `Unsafe`: provably out-of-bounds (`hi < 0` or `lo >= N`).
//! - `Safe`: provably in-bounds (`0 <= lo` and `hi < N`).
//! - `Unknown`: unproved index bound (e.g. unguarded `snprintf` return or
//!   unconstrained variable).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use qcore_contract::array_bounds_contract::ArrayBoundsContractTable;
pub use qcore_core::array_refinement::{ArrayExtent, IndexRefinement, RefinementVerdict};

use crate::legacy_c::{Token, matching, tokenize_with_conditionals};

const C_KEYWORDS: &[&str] = &[
    "if", "else", "for", "while", "do", "switch", "case", "default", "return", "break", "continue",
    "goto", "sizeof", "struct", "union", "enum", "typedef", "static", "extern", "inline", "const",
    "volatile", "void", "char", "short", "int", "long", "float", "double", "signed", "unsigned",
    "_Bool", "bool", "register", "restrict",
];

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !C_KEYWORDS.contains(&s)
}

/// One fixed-size array declaration visible in scope.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ArrayDecl {
    extent: u64,
    is_byte_elem: bool,
    elem_refinement: Option<IndexRefinement>,
}

/// Convert a kernel [`RefinementVerdict`] into the gateway's four-value
/// [`qcore_schemas::verdict::Verdict`].
#[must_use]
pub const fn refinement_verdict_to_verdict(
    verdict: RefinementVerdict,
) -> qcore_schemas::verdict::Verdict {
    match verdict {
        RefinementVerdict::Safe => qcore_schemas::verdict::Verdict::Safe,
        RefinementVerdict::Unknown => qcore_schemas::verdict::Verdict::Unknown,
        RefinementVerdict::Unsafe => qcore_schemas::verdict::Verdict::Unsafe,
    }
}

/// One diagnostic emitted by [`analyze_c_units_array_bounds`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ArrayBoundsDiagnostic {
    pub unit_path: String,
    pub function: String,
    pub line: usize,
    pub array: String,
    pub extent: u64,
    pub verdict: RefinementVerdict,
    pub index_summary: String,
    pub reason: String,
}

impl ArrayBoundsDiagnostic {
    /// Convert this diagnostic's refinement verdict into a gateway [`Verdict`](qcore_schemas::verdict::Verdict).
    #[must_use]
    pub const fn to_verdict(&self) -> qcore_schemas::verdict::Verdict {
        refinement_verdict_to_verdict(self.verdict)
    }
}

/// Compact summary of `ArrayRefinement` / `IndexRefinement` verdict counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArrayRefinementSummary {
    pub verdict: qcore_schemas::verdict::Verdict,
    pub checked_functions: usize,
    pub checked_arrays: usize,
    pub checked_accesses: usize,
    pub safe_accesses: usize,
    pub unknown_accesses: usize,
    pub unsafe_accesses: usize,
}

/// Complete array-bounds refinement audit result across one or more C units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrayBoundsReport {
    pub verdict: RefinementVerdict,
    pub checked_functions: usize,
    pub checked_arrays: usize,
    pub checked_accesses: usize,
    pub safe_accesses: usize,
    pub unknown_accesses: usize,
    pub unsafe_accesses: usize,
    pub function_verdicts: BTreeMap<String, RefinementVerdict>,
    pub diagnostics: Vec<ArrayBoundsDiagnostic>,
}

impl ArrayBoundsReport {
    /// Convert the overall report verdict into a gateway [`Verdict`](qcore_schemas::verdict::Verdict).
    #[must_use]
    pub const fn to_verdict(&self) -> qcore_schemas::verdict::Verdict {
        refinement_verdict_to_verdict(self.verdict)
    }

    /// Return compact summary counts and the gateway [`Verdict`](qcore_schemas::verdict::Verdict).
    #[must_use]
    pub const fn summary(&self) -> ArrayRefinementSummary {
        ArrayRefinementSummary {
            verdict: refinement_verdict_to_verdict(self.verdict),
            checked_functions: self.checked_functions,
            checked_arrays: self.checked_arrays,
            checked_accesses: self.checked_accesses,
            safe_accesses: self.safe_accesses,
            unknown_accesses: self.unknown_accesses,
            unsafe_accesses: self.unsafe_accesses,
        }
    }

    /// Return the gateway [`Verdict`](qcore_schemas::verdict::Verdict) for a single analyzed function.
    #[must_use]
    pub fn function_verdict(&self, function: &str) -> Option<qcore_schemas::verdict::Verdict> {
        self.function_verdicts
            .get(function)
            .copied()
            .map(refinement_verdict_to_verdict)
    }

    /// Return per-function gateway [`Verdict`](qcore_schemas::verdict::Verdict)s for every analyzed function.
    #[must_use]
    pub fn per_function_verdicts(&self) -> BTreeMap<String, qcore_schemas::verdict::Verdict> {
        self.function_verdicts
            .iter()
            .map(|(name, &verdict)| (name.clone(), refinement_verdict_to_verdict(verdict)))
            .collect()
    }
}

type StaticHelperMap = BTreeMap<String, (Vec<String>, Vec<Token>)>;
type StaticCallArgsCollector = Rc<std::cell::RefCell<BTreeMap<String, Vec<IndexRefinement>>>>;

#[derive(Clone, Debug, Default)]
struct FlowState {
    /// Refined bounds for scalar integer variables currently in scope.
    vars: BTreeMap<String, IndexRefinement>,
    /// Base type refinement (e.g. `non_negative()` for unsigned, `top()` for signed)
    /// used when a variable is overwritten by an unmodeled expression.
    base_types: BTreeMap<String, IndexRefinement>,
    /// Element base type refinement for single-level pointer parameters/locals
    /// (e.g. `const unsigned char *src` / `uint8_t *p` -> `[0, 255]`).
    ptr_elem_types: BTreeMap<String, IndexRefinement>,
    /// Declared struct/typedef names for local/parameter variables (e.g. `obj -> "msgpack_object"`),
    /// used to key type-exact field signedness without guessing by field name.
    var_struct_types: BTreeMap<String, String>,
    /// Fixed-size arrays declared in this scope.
    arrays: BTreeMap<String, ArrayDecl>,
    /// Byte arrays provably containing a NUL terminator within `[0, extent - 1]`.
    nul_terminated: BTreeSet<String>,
    /// Pointers guaranteed to lie within `[base, base + strlen(base)]` when non-NULL
    /// (from `quant #bounds ret_ptr_within #BASE`, e.g. `flb_strptime`).
    ptr_within: BTreeMap<String, String>,
    /// Pointers proved non-NULL on the current control-flow path.
    non_null_ptrs: BTreeSet<String>,
    /// Simple pointer aliases (`time_ptr = buf`).
    ptr_alias: BTreeMap<String, String>,
    /// Variables holding `strlen(base)` (`base -> len_var`).
    str_len_of: BTreeMap<String, String>,
    /// Pointer prefixes whose elements were validated in a prior pass to satisfy
    /// `0 <= ptr[k] <= max_hi` for all `0 <= k < len_var`: `ptr -> (len_var, max_hi)`.
    validated_ptr_elem_hi: BTreeMap<String, (String, i128)>,
    /// Intra-unit `static` helper functions whose every `return` yields a constant
    /// integer within `[lo, hi]`.
    static_ret_ranges: Rc<BTreeMap<String, (i128, i128)>>,
    /// Intra-unit `static` helper functions available for bounded constant-arg
    /// evaluation: `name -> (param_names, body_tokens)`.
    static_helpers: Rc<StaticHelperMap>,
    /// In-unit `struct`/`typedef struct` scalar field base types:
    /// `(struct_or_typedef_name, field_name) -> IndexRefinement`.
    struct_field_types: Rc<BTreeMap<(String, String), IndexRefinement>>,
    /// Optional collector populated during pass 1 to record joined argument
    /// refinements at every direct call to an intra-unit `static` function.
    static_call_args: Option<StaticCallArgsCollector>,
    /// Per-line C character literal byte values extracted from raw source
    /// (since the shared lexer normalizes `'...'` tokens to `__qcore_literal__`).
    line_char_literals: Rc<BTreeMap<usize, Vec<i128>>>,
}

impl FlowState {
    fn join_with(&mut self, other: &Self) {
        let keys: Vec<String> = self.vars.keys().cloned().collect();
        for k in keys {
            if let Some(other_ref) = other.vars.get(&k) {
                if let Some(my_ref) = self.vars.get_mut(&k) {
                    *my_ref = my_ref.join(other_ref);
                }
            } else if k.starts_with('*') || k.contains('[') {
                self.vars.remove(&k);
            } else if let Some(base) = self.base_types.get(&k).cloned() {
                self.vars.insert(k, base);
            } else {
                self.vars.insert(k, IndexRefinement::top());
            }
        }
        self.nul_terminated
            .retain(|k| other.nul_terminated.contains(k));
        self.ptr_within
            .retain(|k, v| other.ptr_within.get(k) == Some(v));
        self.non_null_ptrs
            .retain(|k| other.non_null_ptrs.contains(k));
        self.ptr_alias
            .retain(|k, v| other.ptr_alias.get(k) == Some(v));
        self.str_len_of
            .retain(|k, v| other.str_len_of.get(k) == Some(v));
        self.validated_ptr_elem_hi
            .retain(|k, v| other.validated_ptr_elem_hi.get(k) == Some(v));
    }

    fn reset_var(&mut self, name: &str) {
        let base = self
            .base_types
            .get(name)
            .cloned()
            .unwrap_or_else(IndexRefinement::top);
        self.vars.insert(name.to_owned(), base);
        self.invalidate_paths_using(name);
    }

    /// Invalidate cached dereference/subscript path refinements (e.g. `*src`,
    /// `src[i]`) that depend on `var` when `var` is mutated.
    fn invalidate_paths_using(&mut self, var: &str) {
        self.vars.retain(|k, _| {
            if let Some(ptr) = k.strip_prefix('*') {
                return ptr != var;
            }
            if let Some((base, rest)) = k.split_once('[') {
                let idx = rest.strip_suffix(']').unwrap_or(rest);
                return base != var && idx != var;
            }
            true
        });
    }

    /// Conservatively invalidate all cached dereference/subscript path
    /// refinements (e.g. across memory writes, function calls, or loop entries).
    fn invalidate_all_mem_paths(&mut self) {
        self.vars
            .retain(|k, _| !k.starts_with('*') && !k.contains('['));
    }
}

/// Extract a struct/typedef name from C declaration type tokens (ignoring
/// qualifiers and `*`), e.g. `["const", "msgpack_object", "*"] -> Some("msgpack_object")`.
fn extract_struct_type_name(type_tokens: &[&str]) -> Option<String> {
    if base_refinement_for_type(type_tokens).is_some() {
        return None;
    }
    let filtered: Vec<&str> = type_tokens
        .iter()
        .copied()
        .filter(|t| {
            !matches!(
                *t,
                "const"
                    | "volatile"
                    | "restrict"
                    | "static"
                    | "register"
                    | "struct"
                    | "union"
                    | "*"
            )
        })
        .collect();
    if filtered.len() == 1 && is_ident(filtered[0]) {
        Some(filtered[0].to_owned())
    } else {
        None
    }
}

/// Return the element base refinement for a dereference (`*src`) or subscript
/// (`src[i]`) path key from the declared pointer/array element type.
fn elem_base_refinement_for_path(key: &str, state: &FlowState) -> Option<IndexRefinement> {
    let base_name = if let Some(ptr_name) = key.strip_prefix('*') {
        ptr_name
    } else if let Some((arr_name, _)) = key.split_once('[') {
        arr_name
    } else {
        return None;
    };
    state.ptr_elem_types.get(base_name).cloned().or_else(|| {
        state
            .arrays
            .get(base_name)
            .and_then(|d| d.elem_refinement.clone())
    })
}

/// Return the element base refinement for a single-level pointer type
/// (e.g. `const unsigned char *` -> `[0, 255]`, `uint8_t *` -> `[0, 255]`).
/// Returns `None` for multi-level pointers (`unsigned char **`) or non-pointer types.
fn base_refinement_for_ptr_type(type_tokens: &[&str]) -> Option<IndexRefinement> {
    if type_tokens.iter().filter(|&&t| t == "*").count() != 1 {
        return None;
    }
    let elem_tokens: Vec<&str> = type_tokens.iter().copied().filter(|t| *t != "*").collect();
    base_refinement_for_type(&elem_tokens)
}

/// Return a type-exact base refinement for a member path (`obj.via.str.size` or
/// `s.len`) keyed on the root variable's declared struct/typedef type.
fn field_base_refinement_for_path(key: &str, state: &FlowState) -> Option<IndexRefinement> {
    let (root, rest) = key.split_once('.')?;
    let struct_ty = state.var_struct_types.get(root)?;
    if struct_ty == "msgpack_object"
        && matches!(
            rest,
            "via.str.size" | "via.bin.size" | "via.array.size" | "via.map.size" | "via.ext.size"
        )
    {
        return Some(IndexRefinement::range(0, i128::from(u32::MAX)));
    }
    if !rest.contains('.') {
        return state
            .struct_field_types
            .get(&(struct_ty.clone(), rest.to_owned()))
            .cloned();
    }
    None
}

/// Collect scalar field types from top-level `struct Name { ... };` and
/// `typedef struct [Tag] { ... } Alias;` declarations in the translation unit.
fn collect_struct_field_types(tokens: &[Token]) -> BTreeMap<(String, String), IndexRefinement> {
    let mut out = BTreeMap::new();
    let mut idx = 0usize;
    while idx < tokens.len() {
        let is_struct = tokens[idx].text == "struct";
        let is_typedef_struct = tokens[idx].text == "typedef"
            && tokens.get(idx + 1).is_some_and(|t| t.text == "struct");
        if is_struct || is_typedef_struct {
            let start = if is_typedef_struct { idx + 2 } else { idx + 1 };
            let (tag, brace_idx) = if tokens.get(start).is_some_and(|t| t.text == "{") {
                (None, Some(start))
            } else if tokens.get(start).is_some_and(|t| is_ident(&t.text))
                && tokens.get(start + 1).is_some_and(|t| t.text == "{")
            {
                (Some(tokens[start].text.clone()), Some(start + 1))
            } else {
                (None, None)
            };
            if let Some(b_idx) = brace_idx
                && let Some(close_b) = matching(tokens, b_idx, "{", "}")
            {
                let mut names = Vec::new();
                if let Some(t) = tag {
                    names.push(t);
                }
                if is_typedef_struct && tokens.get(close_b + 1).is_some_and(|t| is_ident(&t.text)) {
                    names.push(tokens[close_b + 1].text.clone());
                }
                if !names.is_empty() {
                    let body = &tokens[b_idx + 1..close_b];
                    let mut fi = 0usize;
                    while fi < body.len() {
                        let fend = find_stmt_end(body, fi);
                        let fstmt = if fend > fi && body[fend - 1].text == ";" {
                            &body[fi..fend - 1]
                        } else {
                            &body[fi..fend]
                        };
                        if fstmt.len() >= 2 && is_ident(&fstmt[fstmt.len() - 1].text) {
                            let ftype: Vec<&str> = fstmt[..fstmt.len() - 1]
                                .iter()
                                .map(|t| t.text.as_str())
                                .collect();
                            if let Some(base) = base_refinement_for_type(&ftype) {
                                let fname = fstmt[fstmt.len() - 1].text.clone();
                                for sname in &names {
                                    out.insert((sname.clone(), fname.clone()), base.clone());
                                }
                            }
                        }
                        fi = fend.max(fi + 1);
                    }
                }
                idx = close_b + 1;
                continue;
            }
        }
        if tokens[idx].text == "{"
            && let Some(close) = matching(tokens, idx, "{", "}")
        {
            idx = close + 1;
            continue;
        }
        idx += 1;
    }
    out
}

/// Collect intra-unit `static` helper functions `(param_names, body_tokens)` for
/// bounded constant-argument evaluation.
fn collect_static_helpers(tokens: &[Token]) -> StaticHelperMap {
    let mut out = BTreeMap::new();
    let mut idx = 0usize;
    while idx < tokens.len() {
        if is_ident(&tokens[idx].text)
            && tokens.get(idx + 1).is_some_and(|t| t.text == "(")
            && let Some(close_paren) = matching(tokens, idx + 1, "(", ")")
            && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
            && let Some(close_brace) = matching(tokens, close_paren + 1, "{", "}")
        {
            let header_start = tokens[..idx]
                .iter()
                .rposition(|t| matches!(t.text.as_str(), ";" | "}"))
                .map_or(0, |p| p + 1);
            let is_static = tokens[header_start..idx].iter().any(|t| t.text == "static");
            if is_static {
                let param_slices = split_call_args(&tokens[idx + 2..close_paren]);
                let mut param_names = Vec::new();
                for ps in param_slices {
                    if let Some(last) = ps.last()
                        && is_ident(&last.text)
                    {
                        param_names.push(last.text.clone());
                    }
                }
                if !param_names.is_empty() {
                    let body = tokens[close_paren + 2..close_brace].to_vec();
                    out.insert(tokens[idx].text.clone(), (param_names, body));
                }
            }
            idx = close_brace + 1;
            continue;
        }
        if tokens[idx].text == "{"
            && let Some(close) = matching(tokens, idx, "{", "}")
        {
            idx = close + 1;
            continue;
        }
        idx += 1;
    }
    out
}

/// Bounded concrete evaluator for simple pure-integer `static` helpers called
/// with constant integer arguments (e.g. `mqtt_packet_header(MQTT_CONNACK, 2, buf)`).
/// Fails closed (`None`) on any unsupported construct, unknown variable in a
/// branch/return, or loop exceeding 64 iterations.
fn eval_static_helper_call(
    params: &[String],
    body: &[Token],
    args: &[&[Token]],
    caller_state: &FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) -> Option<i128> {
    let mut env: BTreeMap<String, Option<i128>> = BTreeMap::new();
    for (p, arg) in params.iter().zip(args.iter()) {
        let val = eval_bound_const(arg, caller_state, defines, contracts);
        env.insert(p.clone(), val);
    }
    let mut steps = 0usize;
    match exec_helper_block(body, &mut env, defines, &mut steps)? {
        HelperFlow::Return(v) => Some(v),
        HelperFlow::Continue => None,
    }
}

enum HelperFlow {
    Continue,
    Return(i128),
}

fn eval_helper_expr(
    expr: &[Token],
    env: &BTreeMap<String, Option<i128>>,
    defines: &BTreeMap<String, i128>,
) -> Option<i128> {
    let mut slice = expr;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    if slice.is_empty() {
        return None;
    }
    if slice.len() == 1 {
        if let Some(v) = parse_c_int_literal(&slice[0].text) {
            return Some(v);
        }
        if let Some(v) = defines.get(&slice[0].text) {
            return Some(*v);
        }
        return env.get(&slice[0].text).and_then(|v| *v);
    }
    if slice.len() == 2 && slice[0].text == "-" {
        return eval_helper_expr(&slice[1..], env, defines)?.checked_neg();
    }
    // Precedence: comparisons, bitwise `|`, shifts `<<`/`>>`, `+`/`-`, `*`/`/`/`%`.
    let ops_groups: &[&[&str]] = &[
        &["<=", ">=", "==", "!=", "<", ">"],
        &["|"],
        &["<<", ">>"],
        &["+", "-"],
        &["*", "/", "%"],
    ];
    for group in ops_groups {
        let mut depth = 0usize;
        for idx in (1..slice.len()).rev() {
            match slice[idx].text.as_str() {
                ")" | "]" => depth += 1,
                "(" | "[" => depth = depth.saturating_sub(1),
                _ if depth == 0 => {
                    let two = slice
                        .get(idx + 1)
                        .map(|n| format!("{}{}", slice[idx].text, n.text));
                    if let Some(op2) = two.as_deref()
                        && group.contains(&op2)
                        && idx + 2 < slice.len()
                    {
                        let l = eval_helper_expr(&slice[..idx], env, defines)?;
                        let r = eval_helper_expr(&slice[idx + 2..], env, defines)?;
                        return match op2 {
                            "<=" => Some(i128::from(l <= r)),
                            ">=" => Some(i128::from(l >= r)),
                            "==" => Some(i128::from(l == r)),
                            "!=" => Some(i128::from(l != r)),
                            "<<" if (0..=63).contains(&r) => l.checked_shl(r as u32),
                            ">>" if (0..=63).contains(&r) => l.checked_shr(r as u32),
                            _ => None,
                        };
                    }
                    let op1 = slice[idx].text.as_str();
                    if group.contains(&op1) && idx + 1 < slice.len() {
                        let prev = slice[idx - 1].text.as_str();
                        let next = slice[idx + 1].text.as_str();
                        if (op1 == "<" && (prev == "<" || next == "<" || next == "="))
                            || (op1 == ">"
                                && (prev == ">" || prev == "-" || next == ">" || next == "="))
                            || (op1 == "|" && (prev == "|" || next == "|"))
                        {
                            continue;
                        }
                        let l = eval_helper_expr(&slice[..idx], env, defines)?;
                        let r = eval_helper_expr(&slice[idx + 1..], env, defines)?;
                        return match op1 {
                            "<" => Some(i128::from(l < r)),
                            ">" => Some(i128::from(l > r)),
                            "|" => Some(l | r),
                            "+" => l.checked_add(r),
                            "-" => l.checked_sub(r),
                            "*" => l.checked_mul(r),
                            "/" if r != 0 => l.checked_div(r),
                            "%" if r != 0 => l.checked_rem(r),
                            _ => None,
                        };
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn exec_helper_block(
    tokens: &[Token],
    env: &mut BTreeMap<String, Option<i128>>,
    defines: &BTreeMap<String, i128>,
    steps: &mut usize,
) -> Option<HelperFlow> {
    let mut inner = tokens;
    if inner.len() >= 2
        && inner[0].text == "{"
        && matching(inner, 0, "{", "}") == Some(inner.len() - 1)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let mut i = 0usize;
    while i < inner.len() {
        *steps += 1;
        if *steps > 64 {
            return None;
        }
        match inner[i].text.as_str() {
            "return" => {
                let end = find_stmt_end(inner, i);
                let expr = if end > i + 1 && inner[end - 1].text == ";" {
                    &inner[i + 1..end - 1]
                } else {
                    &inner[i + 1..end]
                };
                return Some(HelperFlow::Return(eval_helper_expr(expr, env, defines)?));
            }
            "if" if inner.get(i + 1).is_some_and(|t| t.text == "(") => {
                let close_p = matching(inner, i + 1, "(", ")")?;
                let cond = &inner[i + 2..close_p];
                let then_start = close_p + 1;
                let then_end = find_stmt_end(inner, then_start);
                let then_slice = &inner[then_start..then_end];
                let cond_val = eval_helper_expr(cond, env, defines)?;
                if inner.get(then_end).is_some_and(|t| t.text == "else") {
                    let else_start = then_end + 1;
                    let else_end = find_stmt_end(inner, else_start);
                    let else_slice = &inner[else_start..else_end];
                    let flow = if cond_val != 0 {
                        exec_helper_block(then_slice, env, defines, steps)?
                    } else {
                        exec_helper_block(else_slice, env, defines, steps)?
                    };
                    if let HelperFlow::Return(v) = flow {
                        return Some(HelperFlow::Return(v));
                    }
                    i = else_end;
                    continue;
                }
                if cond_val != 0
                    && let HelperFlow::Return(v) =
                        exec_helper_block(then_slice, env, defines, steps)?
                {
                    return Some(HelperFlow::Return(v));
                }
                i = then_end;
                continue;
            }
            "do" => {
                let body_start = i + 1;
                let body_end = find_stmt_end(inner, body_start);
                let body_slice = &inner[body_start..body_end];
                if inner.get(body_end).is_none_or(|t| t.text != "while")
                    || inner.get(body_end + 1).is_none_or(|t| t.text != "(")
                {
                    return None;
                }
                let close_p = matching(inner, body_end + 1, "(", ")")?;
                let cond = &inner[body_end + 2..close_p];
                loop {
                    if let HelperFlow::Return(v) =
                        exec_helper_block(body_slice, env, defines, steps)?
                    {
                        return Some(HelperFlow::Return(v));
                    }
                    if eval_helper_expr(cond, env, defines)? == 0 {
                        break;
                    }
                }
                i = if inner.get(close_p + 1).is_some_and(|t| t.text == ";") {
                    close_p + 2
                } else {
                    close_p + 1
                };
                continue;
            }
            "for" | "while" | "switch" | "goto" | "break" | "continue" => return None,
            _ => {}
        }
        let end = find_stmt_end(inner, i);
        let stmt = if end > i && inner[end - 1].text == ";" {
            &inner[i..end - 1]
        } else {
            &inner[i..end]
        };
        if !stmt.is_empty() {
            // `x++` / `++x` / `x--` / `--x`
            if stmt.len() == 3
                && ((is_ident(&stmt[0].text) && stmt[1].text == "+" && stmt[2].text == "+")
                    || (stmt[0].text == "+" && stmt[1].text == "+" && is_ident(&stmt[2].text)))
            {
                let v = if is_ident(&stmt[0].text) {
                    &stmt[0].text
                } else {
                    &stmt[2].text
                };
                let cur = env.get(v).and_then(|x| *x)?;
                env.insert(v.clone(), cur.checked_add(1));
            } else if stmt.len() == 3
                && ((is_ident(&stmt[0].text) && stmt[1].text == "-" && stmt[2].text == "-")
                    || (stmt[0].text == "-" && stmt[1].text == "-" && is_ident(&stmt[2].text)))
            {
                let v = if is_ident(&stmt[0].text) {
                    &stmt[0].text
                } else {
                    &stmt[2].text
                };
                let cur = env.get(v).and_then(|x| *x)?;
                env.insert(v.clone(), cur.checked_sub(1));
            } else if let Some(eq) = stmt.iter().position(|t| t.text == "=")
                && stmt.get(eq + 1).is_none_or(|t| t.text != "=")
                && eq >= 1
            {
                // Ignore pure buffer element writes `buf[i] = ...` (do not alter integer locals).
                if is_ident(&stmt[0].text)
                    && stmt.get(1).is_some_and(|t| t.text == "[")
                    && matching(stmt, 1, "[", "]") == Some(eq - 1)
                {
                    // dead store to output buffer parameter
                } else if is_ident(&stmt[eq - 1].text) {
                    let name = stmt[eq - 1].text.clone();
                    let val = eval_helper_expr(&stmt[eq + 1..], env, defines);
                    env.insert(name, val);
                } else {
                    return None;
                }
            } else if stmt.len() >= 2 && is_ident(&stmt[stmt.len() - 1].text) {
                // Bare scalar declaration `uint8_t byte;`
                env.insert(stmt[stmt.len() - 1].text.clone(), None);
            } else {
                return None;
            }
        }
        i = end.max(i + 1);
    }
    Some(HelperFlow::Continue)
}

/// Strip `#if 0 ... #else ... #endif` dead preprocessor blocks from raw C
/// source while preserving 1-based line numbers (replaced lines become empty).
fn strip_disabled_if0_blocks(source: &str) -> String {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum PpFrame {
        Normal,
        DisabledIf0,
        ActiveAfterIf0,
    }
    let mut stack: Vec<PpFrame> = Vec::new();
    let mut out = String::with_capacity(source.len());
    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        let mut emit_line = !stack.contains(&PpFrame::DisabledIf0);
        if let Some(rest) = trimmed.strip_prefix('#') {
            let dir = rest.trim_start();
            if let Some(after) = dir
                .strip_prefix("if")
                .filter(|r| r.starts_with(char::is_whitespace) || r.starts_with('('))
            {
                let cond = after
                    .split("//")
                    .next()
                    .unwrap_or("")
                    .split("/*")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_start_matches('(')
                    .trim_end_matches(')')
                    .trim();
                let frame = if cond == "0" {
                    PpFrame::DisabledIf0
                } else {
                    PpFrame::Normal
                };
                stack.push(frame);
                emit_line = !stack.contains(&PpFrame::DisabledIf0);
            } else if dir
                .strip_prefix("ifdef")
                .or_else(|| dir.strip_prefix("ifndef"))
                .is_some_and(|r| r.starts_with(char::is_whitespace))
            {
                stack.push(PpFrame::Normal);
            } else if dir.strip_prefix("else").is_some_and(|r| {
                r.is_empty() || r.starts_with(char::is_whitespace) || r.starts_with('/')
            }) {
                if let Some(top) = stack.last_mut() {
                    if *top == PpFrame::DisabledIf0 {
                        *top = PpFrame::ActiveAfterIf0;
                    } else if *top == PpFrame::ActiveAfterIf0 {
                        *top = PpFrame::DisabledIf0;
                    }
                }
                emit_line = !stack.contains(&PpFrame::DisabledIf0);
            } else if let Some(after) = dir
                .strip_prefix("elif")
                .filter(|r| r.starts_with(char::is_whitespace) || r.starts_with('('))
            {
                let cond = after
                    .split("//")
                    .next()
                    .unwrap_or("")
                    .split("/*")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_start_matches('(')
                    .trim_end_matches(')')
                    .trim();
                if let Some(top) = stack.last_mut() {
                    *top = if cond == "0" {
                        PpFrame::DisabledIf0
                    } else {
                        PpFrame::Normal
                    };
                }
                emit_line = !stack.contains(&PpFrame::DisabledIf0);
            } else if dir.strip_prefix("endif").is_some_and(|r| {
                r.is_empty() || r.starts_with(char::is_whitespace) || r.starts_with('/')
            }) {
                stack.pop();
                emit_line = !stack.contains(&PpFrame::DisabledIf0);
            }
        }
        if emit_line {
            out.push_str(raw_line);
        }
        out.push('\n');
    }
    out
}

/// One line-numbered `#define NAME INT` (`Some(v)`) or `#undef NAME` (`None`) event.
type DefineEvent = (usize, String, Option<i128>);

/// Standard immutable cryptographic digest-length macros (FIPS 180-4 / RFC 1321)
/// used as fallbacks when system headers are not expanded under `--source-dir`.
fn default_crypto_defines() -> BTreeMap<String, i128> {
    BTreeMap::from([
        ("MD5_DIGEST_LENGTH".to_owned(), 16i128),
        ("SHA_DIGEST_LENGTH".to_owned(), 20),
        ("SHA224_DIGEST_LENGTH".to_owned(), 28),
        ("SHA256_DIGEST_LENGTH".to_owned(), 32),
        ("SHA384_DIGEST_LENGTH".to_owned(), 48),
        ("SHA512_DIGEST_LENGTH".to_owned(), 64),
        ("EVP_MAX_MD_SIZE".to_owned(), 64),
    ])
}

/// Parse line-ordered `#define NAME INTEGER` and `#undef NAME` events from C source
/// (after `#if 0` stripping).
fn extract_integer_define_events(source: &str) -> Vec<DefineEvent> {
    let mut events = Vec::new();
    for (line_idx, raw_line) in source.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.trim();
        let Some(rest) = line.strip_prefix('#') else {
            continue;
        };
        let rest = rest.trim_start();
        if let Some(after_undef) = rest
            .strip_prefix("undef")
            .filter(|r| r.starts_with(char::is_whitespace))
        {
            let rest = after_undef.trim_start();
            let name_end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            if name_end > 0 {
                events.push((line_no, rest[..name_end].to_owned(), None));
            }
            continue;
        }
        let Some(rest) = rest.strip_prefix("define") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let rest = rest.trim_start();
        let name_end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if name_end == 0 {
            continue;
        }
        let name = &rest[..name_end];
        let after = &rest[name_end..];
        // Skip function-like macros `#define FOO(x) ...`.
        if after.starts_with('(') {
            continue;
        }
        let val_str = after
            .split("//")
            .next()
            .unwrap_or("")
            .split("/*")
            .next()
            .unwrap_or("")
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim();
        if let Some(v) = parse_c_int_literal(val_str) {
            events.push((line_no, name.to_owned(), Some(v)));
        } else {
            // Non-integer redefinition invalidates any prior integer `#define`.
            events.push((line_no, name.to_owned(), None));
        }
    }
    events
}

/// Resolve active integer `#define`s at a given 1-based source line.
fn defines_at_line(events: &[DefineEvent], line: usize) -> BTreeMap<String, i128> {
    let mut out = default_crypto_defines();
    for (ev_line, name, val) in events {
        if *ev_line > line {
            break;
        }
        match val {
            Some(v) => {
                out.insert(name.clone(), *v);
            }
            None => {
                out.remove(name);
            }
        }
    }
    out
}

/// Resolve integer `#define`s active for a function spanning `[start_line, end_line]`.
/// Replays file-scope events up to `start_line`, then applies function-local
/// `#define`s within `(start_line, end_line]`. If a macro is redefined to multiple
/// distinct values inside the same function body, it is dropped fail-closed.
fn defines_for_function(
    events: &[DefineEvent],
    start_line: usize,
    end_line: usize,
) -> BTreeMap<String, i128> {
    let mut out = defines_at_line(events, start_line);
    let mut local_vals: BTreeMap<&str, Option<i128>> = BTreeMap::new();
    for (ev_line, name, val) in events {
        if *ev_line <= start_line {
            continue;
        }
        if *ev_line > end_line {
            break;
        }
        if let Some(v) = val {
            local_vals
                .entry(name.as_str())
                .and_modify(|existing| {
                    if *existing != Some(*v) {
                        *existing = None;
                    }
                })
                .or_insert(Some(*v));
        }
    }
    for (name, val_opt) in local_vals {
        match val_opt {
            Some(v) => {
                out.insert(name.to_owned(), v);
            }
            None => {
                out.remove(name);
            }
        }
    }
    out
}

fn parse_c_int_literal(s: &str) -> Option<i128> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|r| r.strip_suffix('\''))
    {
        let bytes = inner.as_bytes();
        return match bytes {
            [b] if *b != b'\\' && b.is_ascii() => Some(i128::from(*b)),
            [b'\\', b'n'] => Some(10),
            [b'\\', b'r'] => Some(13),
            [b'\\', b't'] => Some(9),
            [b'\\', b'0'] => Some(0),
            [b'\\', b'\\'] => Some(92),
            [b'\\', b'\''] => Some(39),
            _ => None,
        };
    }
    let (neg, body) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest.trim())
    } else {
        (false, trimmed)
    };
    let body = body.trim_end_matches(['u', 'U', 'l', 'L']);
    if body.is_empty() {
        return None;
    }
    let parsed = if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        i128::from_str_radix(hex, 16).ok()?
    } else if body.len() > 1 && body.starts_with('0') && body.bytes().all(|b| b.is_ascii_digit()) {
        i128::from_str_radix(&body[1..], 8).ok()?
    } else {
        body.parse::<i128>().ok()?
    };
    Some(if neg { -parsed } else { parsed })
}

fn base_refinement_for_type(type_tokens: &[&str]) -> Option<IndexRefinement> {
    if type_tokens.is_empty() || type_tokens.contains(&"*") {
        return None;
    }
    if type_tokens.contains(&"uint8_t") {
        return Some(IndexRefinement::range(0, 255));
    }
    if type_tokens.contains(&"uint16_t") {
        return Some(IndexRefinement::range(0, 65535));
    }
    if type_tokens.contains(&"unsigned") {
        if type_tokens.contains(&"char") {
            return Some(IndexRefinement::range(0, 255));
        }
        if type_tokens.contains(&"short") {
            return Some(IndexRefinement::range(0, 65535));
        }
        return Some(IndexRefinement::non_negative());
    }
    if type_tokens.contains(&"uint32_t") || type_tokens.contains(&"u32") {
        return Some(IndexRefinement::range(0, i128::from(u32::MAX)));
    }
    if type_tokens.contains(&"uint64_t") || type_tokens.contains(&"u64") {
        return Some(IndexRefinement::range(0, i128::from(u64::MAX)));
    }
    if type_tokens.iter().any(|t| {
        matches!(
            *t,
            "size_t" | "__SIZE_TYPE__" | "uintptr_t" | "u_int" | "u_long"
        )
    }) {
        return Some(IndexRefinement::non_negative());
    }
    if type_tokens.iter().any(|t| {
        matches!(
            *t,
            "int"
                | "long"
                | "short"
                | "char"
                | "ssize_t"
                | "ptrdiff_t"
                | "__PTRDIFF_TYPE__"
                | "int8_t"
                | "int16_t"
                | "int32_t"
                | "int64_t"
                | "intptr_t"
        )
    }) {
        return Some(IndexRefinement::top());
    }
    None
}

fn is_byte_elem_type(type_tokens: &[&str]) -> bool {
    !type_tokens.contains(&"*")
        && type_tokens
            .iter()
            .any(|t| matches!(*t, "char" | "uint8_t" | "int8_t" | "u8" | "i8"))
}

fn eval_const_extent(expr: &[Token], defines: &BTreeMap<String, i128>) -> Option<u64> {
    let val = eval_const_expr(expr, defines)?;
    u64::try_from(val).ok().filter(|&n| n > 0)
}

fn eval_const_expr(expr: &[Token], defines: &BTreeMap<String, i128>) -> Option<i128> {
    let mut slice = expr;
    while slice.len() >= 2
        && slice.first().is_some_and(|t| t.text == "(")
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    if slice.is_empty() {
        return None;
    }
    if slice.len() == 1 {
        return parse_c_int_literal(&slice[0].text)
            .or_else(|| defines.get(&slice[0].text).copied());
    }
    if slice.len() == 2 && slice[0].text == "-" {
        return eval_const_expr(&slice[1..], defines)?.checked_neg();
    }
    // Binary constant expressions in precedence order:
    // 1. Additive (`+`, `-`) right-to-left first so `64 * 2 + 1` parses as `(64 * 2) + 1`.
    for ops in [&["+", "-"][..], &["*", "/"][..]] {
        let mut depth = 0usize;
        for idx in (1..slice.len().saturating_sub(1)).rev() {
            match slice[idx].text.as_str() {
                ")" => depth += 1,
                "(" => depth = depth.saturating_sub(1),
                op if depth == 0 && ops.contains(&op) => {
                    let l = eval_const_expr(&slice[..idx], defines)?;
                    let r = eval_const_expr(&slice[idx + 1..], defines)?;
                    return match op {
                        "+" => l.checked_add(r),
                        "-" => l.checked_sub(r),
                        "*" => l.checked_mul(r),
                        "/" if r != 0 => l.checked_div(r),
                        _ => None,
                    };
                }
                _ => {}
            }
        }
    }
    None
}

fn eval_sizeof_const(
    slice: &[Token],
    arrays: &BTreeMap<String, ArrayDecl>,
) -> Option<(i128, usize)> {
    if slice.len() >= 4
        && slice[0].text == "sizeof"
        && slice[1].text == "("
        && let Some(close) = matching(slice, 1, "(", ")")
    {
        let inner = &slice[2..close];
        if inner.len() == 1
            && let Some(decl) = arrays.get(&inner[0].text)
        {
            // Check `sizeof(arr) / sizeof(arr[0])` or `sizeof(arr) / sizeof(*arr)`.
            if close + 5 < slice.len()
                && slice[close + 1].text == "/"
                && slice[close + 2].text == "sizeof"
                && slice[close + 3].text == "("
                && let Some(close2) = matching(slice, close + 3, "(", ")")
            {
                let denom = &slice[close + 4..close2];
                let matches_elem = (denom.len() == 4
                    && denom[0].text == inner[0].text
                    && denom[1].text == "["
                    && denom[2].text == "0"
                    && denom[3].text == "]")
                    || (denom.len() == 2 && denom[0].text == "*" && denom[1].text == inner[0].text);
                if matches_elem {
                    return Some((i128::from(decl.extent), close2 + 1));
                }
            }
            if decl.is_byte_elem {
                return Some((i128::from(decl.extent), close + 1));
            }
        }
    }
    None
}

/// Split a parenthesized argument list into top-level comma-separated slices.
fn split_call_args(tokens: &[Token]) -> Vec<&[Token]> {
    let mut args = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    for (i, tok) in tokens.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                args.push(&tokens[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < tokens.len() {
        args.push(&tokens[start..]);
    }
    args
}

/// Extract a canonical key for a variable, member-access chain (`x`, `a.b.c`,
/// `a->b.c`), simple dereference (`*src`), or simple subscript (`src[i]`, `src[0]`).
fn extract_path_key(tokens: &[Token]) -> Option<String> {
    let mut slice = tokens;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    if slice.is_empty() {
        return None;
    }
    // Simple dereference `*p`
    if slice.len() == 2 && slice[0].text == "*" && is_ident(&slice[1].text) {
        return Some(format!("*{}", slice[1].text));
    }
    // Simple subscript `arr[idx]` where `idx` is an identifier or integer literal.
    if slice.len() >= 4
        && is_ident(&slice[0].text)
        && slice[1].text == "["
        && matching(slice, 1, "[", "]") == Some(slice.len() - 1)
    {
        let idx_toks = &slice[2..slice.len() - 1];
        if idx_toks.len() == 1
            && (is_ident(&idx_toks[0].text) || parse_c_int_literal(&idx_toks[0].text).is_some())
        {
            return Some(format!("{}[{}]", slice[0].text, idx_toks[0].text));
        }
        return None;
    }
    if !is_ident(&slice[0].text) {
        return None;
    }
    let mut out = slice[0].text.clone();
    let mut i = 1usize;
    while i < slice.len() {
        if slice[i].text == "." && i + 1 < slice.len() && is_ident(&slice[i + 1].text) {
            out.push('.');
            out.push_str(&slice[i + 1].text);
            i += 2;
        } else if slice[i].text == "-"
            && i + 2 < slice.len()
            && slice[i + 1].text == ">"
            && is_ident(&slice[i + 2].text)
        {
            out.push('.');
            out.push_str(&slice[i + 2].text);
            i += 3;
        } else {
            return None;
        }
    }
    Some(out)
}

/// True when `tokens` contains a top-level binary or ternary operator (outside
/// `(...)` and `[...]`). Used to ensure a leading C cast `(T) x >> 4` binds
/// only to its unary operand `x`, not across `>> 4`.
fn has_top_level_binary_or_ternary_op(tokens: &[Token]) -> bool {
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            _ if depth == 0 => match tok.text.as_str() {
                "?" | ":" | "&" | "|" | "^" | "/" | "%" | "<" | "=" | "!" => {
                    return true;
                }
                ">" => {
                    let is_arrow = idx > 0 && tokens[idx - 1].text == "-";
                    if !is_arrow {
                        return true;
                    }
                }
                "*" if idx > 0 => return true,
                "+" if idx > 0
                    && tokens.get(idx + 1).is_none_or(|t| t.text != "+")
                    && tokens[idx - 1].text != "+" =>
                {
                    return true;
                }
                "-" if idx > 0
                    && tokens
                        .get(idx + 1)
                        .is_none_or(|t| t.text != "-" && t.text != ">")
                    && tokens[idx - 1].text != "-" =>
                {
                    return true;
                }
                _ => {}
            },
            _ => {}
        }
    }
    false
}

/// Evaluate an index expression to a conservative [`IndexRefinement`].
fn eval_index_expr(
    expr: &[Token],
    state: &FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) -> IndexRefinement {
    let mut slice = expr;
    // Strip outer parentheses and leading C casts `(size_t) x`.
    loop {
        if slice.len() >= 2
            && slice[0].text == "("
            && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
        {
            slice = &slice[1..slice.len() - 1];
            continue;
        }
        if slice.first().is_some_and(|t| t.text == "(")
            && let Some(close) = matching(slice, 0, "(", ")")
            && close + 1 < slice.len()
            && !has_top_level_binary_or_ternary_op(&slice[close + 1..])
        {
            let cast_tokens: Vec<&str> = slice[1..close].iter().map(|t| t.text.as_str()).collect();
            if let Some(cast_base) = base_refinement_for_type(&cast_tokens) {
                let inner = eval_index_expr(&slice[close + 1..], state, defines, contracts);
                if cast_base.lo == Some(0)
                    && let Some(hi) = cast_base.hi
                {
                    // Unsigned narrow cast (e.g. `(unsigned char)`, `(uint8_t)`):
                    // C11 §6.3.1.3 reduces modulo 2^N into `[0, hi]`.
                    if inner.lo.is_some_and(|l| l >= 0) && inner.hi.is_some_and(|h| h <= hi) {
                        return inner;
                    }
                    return cast_base;
                }
                if cast_base.lo == Some(0) && inner.lo.is_none() {
                    return inner.narrow_ge(0);
                }
                return inner;
            }
        }
        break;
    }
    if slice.is_empty() {
        return IndexRefinement::top();
    }

    // Contracted call result refinement (`quant #bounds ret_range` / `ret_le` / `ret_lt`).
    if slice.len() >= 3
        && is_ident(&slice[0].text)
        && slice[1].text == "("
        && matching(slice, 1, "(", ")") == Some(slice.len() - 1)
    {
        let callee = slice[0].text.as_str();
        if let Some((lo, hi)) = contracts.ret_range_of(callee) {
            return IndexRefinement::range(lo, hi);
        }
        if let Some(&(lo, hi)) = state.static_ret_ranges.get(callee) {
            return IndexRefinement::range(lo, hi);
        }
        if let Some((params, body)) = state.static_helpers.get(callee) {
            let args = split_call_args(&slice[2..slice.len() - 1]);
            if args.len() == params.len()
                && let Some(val) =
                    eval_static_helper_call(params, body, &args, state, defines, contracts)
            {
                return IndexRefinement::exact(val);
            }
        }
        if let Some(str_idx) = contracts.ret_strlen_param_of(callee) {
            let args = split_call_args(&slice[2..slice.len() - 1]);
            if let Some(arg) = args.get(str_idx)
                && arg.len() == 1
                && is_ident(&arg[0].text)
                && state.nul_terminated.contains(&arg[0].text)
                && let Some(decl) = state.arrays.get(&arg[0].text)
                && decl.is_byte_elem
                && decl.extent >= 1
            {
                return IndexRefinement::range(0, i128::from(decl.extent) - 1);
            }
        }
        if let Some((len_idx, strict_lt, may_be_neg_one)) = contracts.ret_bound_param_of(callee) {
            let args = split_call_args(&slice[2..slice.len() - 1]);
            if let Some(arg) = args.get(len_idx)
                && let Some(bound) = eval_bound_const(arg, state, defines, contracts)
            {
                let hi = if strict_lt { bound - 1 } else { bound };
                let lo = if may_be_neg_one { -1 } else { 0 };
                if hi >= lo {
                    return IndexRefinement::range(lo, hi);
                }
            }
        }
        return IndexRefinement::top();
    }

    // Exact `sizeof(arr)` or `sizeof(arr) / sizeof(arr[0])`.
    if let Some((val, consumed)) = eval_sizeof_const(slice, &state.arrays) {
        if consumed == slice.len() {
            return IndexRefinement::exact(val);
        }
        if consumed + 2 <= slice.len() {
            let op = slice[consumed].text.as_str();
            if let Some(rhs) = eval_const_expr(&slice[consumed + 1..], defines) {
                if op == "-"
                    && let Some(res) = val.checked_sub(rhs)
                {
                    return IndexRefinement::exact(res);
                }
                if op == "+"
                    && let Some(res) = val.checked_add(rhs)
                {
                    return IndexRefinement::exact(res);
                }
            }
        }
    }

    // Pure constant expression.
    if let Some(c) = eval_const_expr(slice, defines) {
        return IndexRefinement::exact(c);
    }

    // Single variable / member / dereference / subscript path (`x`, `v->via.str.size`,
    // `*src`, `src[i]`) or `x++` / `++x` / `x--` / `--x`.
    if let Some(key) = extract_path_key(slice) {
        let mut r = state
            .vars
            .get(&key)
            .cloned()
            .unwrap_or_else(IndexRefinement::top);
        if let Some(elem_base) = elem_base_refinement_for_path(&key, state) {
            if let Some(elo) = elem_base.lo {
                r = r.narrow_ge(elo);
            }
            if let Some(ehi) = elem_base.hi {
                r = r.narrow_le(ehi);
            }
        } else if r.lo.is_none()
            && let Some(field_base) = field_base_refinement_for_path(&key, state)
            && field_base.lo == Some(0)
        {
            r = r.narrow_ge(0);
        }
        return r;
    }
    // Complex subscript `src[expr]` or `*src++` / `*++src` on a typed pointer/array.
    if slice.len() == 4
        && slice[0].text == "*"
        && ((is_ident(&slice[1].text) && slice[2].text == "+" && slice[3].text == "+")
            || (slice[1].text == "+" && slice[2].text == "+" && is_ident(&slice[3].text)))
    {
        let ptr_name = if is_ident(&slice[1].text) {
            &slice[1].text
        } else {
            &slice[3].text
        };
        if let Some(elem_base) = state.ptr_elem_types.get(ptr_name).cloned().or_else(|| {
            state
                .arrays
                .get(ptr_name)
                .and_then(|d| d.elem_refinement.clone())
        }) {
            return elem_base;
        }
    }
    if slice.len() >= 4
        && is_ident(&slice[0].text)
        && slice[1].text == "["
        && matching(slice, 1, "[", "]") == Some(slice.len() - 1)
        && let Some(elem_base) = state
            .ptr_elem_types
            .get(&slice[0].text)
            .cloned()
            .or_else(|| {
                state
                    .arrays
                    .get(&slice[0].text)
                    .and_then(|d| d.elem_refinement.clone())
            })
    {
        return elem_base;
    }
    if slice.len() == 3
        && ((slice[0].text == "+" && slice[1].text == "+" && is_ident(&slice[2].text))
            || (is_ident(&slice[0].text) && slice[1].text == "+" && slice[2].text == "+"))
    {
        let name = if is_ident(&slice[0].text) {
            &slice[0].text
        } else {
            &slice[2].text
        };
        let base = state
            .vars
            .get(name)
            .cloned()
            .unwrap_or_else(IndexRefinement::top);
        return if slice[0].text == "+" {
            base.add_const(1)
        } else {
            base
        };
    }
    if slice.len() == 3
        && ((slice[0].text == "-" && slice[1].text == "-" && is_ident(&slice[2].text))
            || (is_ident(&slice[0].text) && slice[1].text == "-" && slice[2].text == "-"))
    {
        let name = if is_ident(&slice[0].text) {
            &slice[0].text
        } else {
            &slice[2].text
        };
        let base = state
            .vars
            .get(name)
            .cloned()
            .unwrap_or_else(IndexRefinement::top);
        return if slice[0].text == "-" {
            base.add_const(-1)
        } else {
            base
        };
    }

    // Top-level ternary `cond ? a : b` -> sound join of both branches.
    {
        let mut depth = 0usize;
        let mut q_pos = None;
        let mut nested_q = 0usize;
        let mut c_pos = None;
        for (idx, tok) in slice.iter().enumerate() {
            if tok.text == "(" || tok.text == "[" {
                depth += 1;
            } else if tok.text == ")" || tok.text == "]" {
                depth = depth.saturating_sub(1);
            } else if depth == 0 {
                if tok.text == "?" {
                    if q_pos.is_none() {
                        q_pos = Some(idx);
                    } else {
                        nested_q += 1;
                    }
                } else if tok.text == ":" && q_pos.is_some() {
                    if nested_q == 0 {
                        c_pos = Some(idx);
                        break;
                    }
                    nested_q -= 1;
                }
            }
        }
        if let (Some(q), Some(c)) = (q_pos, c_pos)
            && q + 1 < c
            && c + 1 < slice.len()
        {
            let cond = &slice[..q];
            let mut then_state = state.clone();
            narrow_state_by_condition(cond, true, &mut then_state, defines, contracts);
            let mut else_state = state.clone();
            narrow_state_by_condition(cond, false, &mut else_state, defines, contracts);
            let a = eval_index_expr(&slice[q + 1..c], &then_state, defines, contracts);
            let b = eval_index_expr(&slice[c + 1..], &else_state, defines, contracts);
            return a.join(&b);
        }
    }

    // Top-level C boolean expressions (`||`, `&&`, `==`, `!=`, `<`, `<=`, `>`, `>=`,
    // unary `!`) always evaluate to `0` or `1` (`[0, 1]`, C11 §6.5.3.3/8/9/13/14,
    // e.g. `mon_lengths[isleap(year)]`).
    if is_top_level_c_bool_expr(slice) {
        return IndexRefinement::range(0, 1);
    }

    // Top-level binary operators in C lowest-to-highest precedence order:
    // 1. Bitwise `&` (lowest among these): `expr & CONST_MASK` (when `CONST_MASK >= 0`)
    //    always clears the sign bit and all bits above `CONST_MASK` in two's complement
    //    -> `[0, CONST_MASK]` (or tighter `[0, min(hi, CONST_MASK)]` when `lhs >= 0`).
    {
        let mut depth = 0usize;
        for (idx, tok) in slice.iter().enumerate() {
            if tok.text == "(" || tok.text == "[" {
                depth += 1;
            } else if tok.text == ")" || tok.text == "]" {
                depth = depth.saturating_sub(1);
            } else if depth == 0
                && idx > 0
                && idx + 1 < slice.len()
                && tok.text == "&"
                && slice.get(idx + 1).is_none_or(|t| t.text != "&")
                && slice
                    .get(idx.saturating_sub(1))
                    .is_none_or(|t| t.text != "&")
            {
                if let Some(mask) = eval_bound_const(&slice[idx + 1..], state, defines, contracts)
                    && mask >= 0
                {
                    let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                    let hi = if lhs.lo.is_some_and(|l| l >= 0) {
                        lhs.hi.map_or(mask, |h| h.min(mask))
                    } else {
                        mask
                    };
                    return IndexRefinement::range(0, hi);
                }
                if let Some(mask) = eval_bound_const(&slice[..idx], state, defines, contracts)
                    && mask >= 0
                {
                    let rhs = eval_index_expr(&slice[idx + 1..], state, defines, contracts);
                    let hi = if rhs.lo.is_some_and(|l| l >= 0) {
                        rhs.hi.map_or(mask, |h| h.min(mask))
                    } else {
                        mask
                    };
                    return IndexRefinement::range(0, hi);
                }
            }
        }
    }

    // 2. Right shift `>>`: for non-negative `lhs` (`lo >= 0`) and `0 <= S < 64`,
    //    `lhs >> S` yields `[lo >> S, hi >> S]`.
    {
        let mut depth = 0usize;
        for idx in (1..slice.len().saturating_sub(2)).rev() {
            match slice[idx].text.as_str() {
                ")" | "]" => depth += 1,
                "(" | "[" => depth = depth.saturating_sub(1),
                ">" if depth == 0
                    && slice.get(idx + 1).is_some_and(|t| t.text == ">")
                    && slice
                        .get(idx.saturating_sub(1))
                        .is_none_or(|t| t.text != ">" && t.text != "-") =>
                {
                    if let Some(shift) =
                        eval_bound_const(&slice[idx + 2..], state, defines, contracts)
                        && (0..64).contains(&shift)
                    {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        if let Some(lo) = lhs.lo
                            && lo >= 0
                        {
                            let shift_u32 = shift as u32;
                            let new_lo = lo >> shift_u32;
                            let new_hi = lhs.hi.map(|hi| hi >> shift_u32);
                            return IndexRefinement {
                                lo: Some(new_lo),
                                hi: new_hi,
                                symbolic_lt: Vec::new(),
                            };
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // 3. Additive (`+`, `-`) so `i * 2 + 1` splits as `(i * 2) + 1`.
    let mut depth = 0usize;
    for (idx, tok) in slice.iter().enumerate() {
        if tok.text == "(" || tok.text == "[" {
            depth += 1;
        } else if tok.text == ")" || tok.text == "]" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && idx > 0 && idx + 1 < slice.len() {
            match tok.text.as_str() {
                "+" if slice.get(idx + 1).is_none_or(|t| t.text != "+")
                    && slice
                        .get(idx.saturating_sub(1))
                        .is_none_or(|t| t.text != "+") =>
                {
                    if let Some(k) = eval_const_expr(&slice[idx + 1..], defines) {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        return lhs.add_const(k);
                    }
                }
                "-" if slice
                    .get(idx + 1)
                    .is_none_or(|t| t.text != "-" && t.text != ">")
                    && slice
                        .get(idx.saturating_sub(1))
                        .is_none_or(|t| t.text != "-") =>
                {
                    // `len_var - (p - base)` where `p` is non-NULL within `base` and
                    // `len_var == strlen(base)` -> provably `>= 0` (Lean `ptr_within_remaining_nonneg`).
                    let lhs_toks = &slice[..idx];
                    let mut rhs_toks = &slice[idx + 1..];
                    while rhs_toks.len() >= 2
                        && rhs_toks[0].text == "("
                        && matching(rhs_toks, 0, "(", ")") == Some(rhs_toks.len() - 1)
                    {
                        rhs_toks = &rhs_toks[1..rhs_toks.len() - 1];
                    }
                    if lhs_toks.len() == 1
                        && is_ident(&lhs_toks[0].text)
                        && rhs_toks.len() == 1
                        && is_ident(&rhs_toks[0].text)
                    {
                        // `p - base` where `p` is non-NULL within `base` (`strchr` / `flb_strptime`)
                        // -> provably `>= 0` (Lean `ptr_within_offset_nonneg`).
                        let p_var = &lhs_toks[0].text;
                        let base_var = &rhs_toks[0].text;
                        let base_resolved = state
                            .ptr_alias
                            .get(base_var)
                            .map_or(base_var.as_str(), String::as_str);
                        if state.non_null_ptrs.contains(p_var)
                            && state.ptr_within.get(p_var).is_some_and(|b| {
                                b == base_var
                                    || b == base_resolved
                                    || state
                                        .ptr_alias
                                        .get(b)
                                        .is_some_and(|ab| ab == base_var || ab == base_resolved)
                            })
                        {
                            return IndexRefinement::non_negative();
                        }
                    }
                    if lhs_toks.len() == 1
                        && is_ident(&lhs_toks[0].text)
                        && rhs_toks.len() == 3
                        && is_ident(&rhs_toks[0].text)
                        && rhs_toks[1].text == "-"
                        && is_ident(&rhs_toks[2].text)
                    {
                        let len_var = &lhs_toks[0].text;
                        let p_var = &rhs_toks[0].text;
                        let base_var = &rhs_toks[2].text;
                        let base_resolved = state
                            .ptr_alias
                            .get(base_var)
                            .map_or(base_var.as_str(), String::as_str);
                        let p_within_base = state.non_null_ptrs.contains(p_var)
                            && state.ptr_within.get(p_var).is_some_and(|b| {
                                b == base_var
                                    || b == base_resolved
                                    || state
                                        .ptr_alias
                                        .get(b)
                                        .is_some_and(|ab| ab == base_var || ab == base_resolved)
                            });
                        let len_matches_base =
                            state.str_len_of.get(base_var).is_some_and(|l| l == len_var)
                                || state
                                    .str_len_of
                                    .get(base_resolved)
                                    .is_some_and(|l| l == len_var);
                        if p_within_base && len_matches_base {
                            return IndexRefinement::non_negative();
                        }
                    }
                    if let Some(k) = eval_const_expr(&slice[idx + 1..], defines) {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        return lhs.add_const(-k);
                    }
                }
                _ => {}
            }
        }
    }

    // 4. Multiplicative (`%`, `*`), scanned right-to-left for left-associativity
    //    so `x * 2 % 8` splits as `(x * 2) % 8`.
    let mut depth = 0usize;
    for idx in (1..slice.len().saturating_sub(1)).rev() {
        match slice[idx].text.as_str() {
            ")" | "]" => depth += 1,
            "(" | "[" => depth = depth.saturating_sub(1),
            "%" if depth == 0 => {
                if let Some(modulus) =
                    eval_bound_const(&slice[idx + 1..], state, defines, contracts)
                    && modulus > 0
                {
                    let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                    if lhs.lo.is_some_and(|lo| lo >= 0) {
                        let hi = lhs.hi.map_or(modulus - 1, |h| h.min(modulus - 1));
                        return IndexRefinement::range(0, hi);
                    }
                }
            }
            "*" if depth == 0 => {
                if let Some(k) = eval_const_expr(&slice[idx + 1..], defines)
                    && k > 0
                {
                    let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                    return IndexRefinement {
                        lo: lhs.lo.and_then(|l| l.checked_mul(k)),
                        hi: lhs.hi.and_then(|h| h.checked_mul(k)),
                        symbolic_lt: Vec::new(),
                    };
                }
                if let Some(k) = eval_const_expr(&slice[..idx], defines)
                    && k > 0
                {
                    let rhs = eval_index_expr(&slice[idx + 1..], state, defines, contracts);
                    return IndexRefinement {
                        lo: rhs.lo.and_then(|l| l.checked_mul(k)),
                        hi: rhs.hi.and_then(|h| h.checked_mul(k)),
                        symbolic_lt: Vec::new(),
                    };
                }
            }
            _ => {}
        }
    }

    IndexRefinement::top()
}

/// Return true when `slice` is a top-level C boolean expression (`||`, `&&`,
/// `==`, `!=`, `<`, `<=`, `>`, `>=`, or unary `!`), which by C11 always
/// evaluates to `0` or `1` (`[0, 1]`).
fn is_top_level_c_bool_expr(slice: &[Token]) -> bool {
    if slice.is_empty() {
        return false;
    }
    if slice[0].text == "!" && slice.len() >= 2 && slice[1].text != "=" {
        return true;
    }
    let mut depth = 0usize;
    for (idx, tok) in slice.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            _ if depth == 0 && idx > 0 && idx + 1 < slice.len() => {
                let next = slice.get(idx + 1).map(|t| t.text.as_str());
                let prev = slice.get(idx - 1).map(|t| t.text.as_str());
                match tok.text.as_str() {
                    "|" if next == Some("|") => return true,
                    "&" if next == Some("&") => return true,
                    "=" if next == Some("=") => return true,
                    "!" if next == Some("=") => return true,
                    "<" if next != Some("<") && prev != Some("<") => return true,
                    ">" if next != Some(">") && prev != Some(">") && prev != Some("-") => {
                        return true;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    false
}

/// Strip outer parentheses and leading C type casts (`(const char *) expr`).
fn strip_parens_and_casts(mut slice: &[Token]) -> &[Token] {
    loop {
        while slice.len() >= 2
            && slice[0].text == "("
            && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
        {
            slice = &slice[1..slice.len() - 1];
        }
        if slice.first().is_some_and(|t| t.text == "(")
            && let Some(close) = matching(slice, 0, "(", ")")
            && close + 1 < slice.len()
        {
            let inner = &slice[1..close];
            let looks_like_cast = inner.iter().any(|t| {
                matches!(
                    t.text.as_str(),
                    "*" | "const" | "void" | "char" | "unsigned" | "signed" | "int" | "long"
                )
            });
            if looks_like_cast {
                slice = &slice[close + 1..];
                continue;
            }
        }
        break;
    }
    slice
}

/// Unwrap either a direct call expression or every association arm of a C11
/// `_Generic(controlling, type1: expr1, ..., default: exprN)` expression
/// (as emitted by glibc's C23 `QChar` `strchr`/`strrchr`/`strstr` macros).
fn unwrap_call_or_generic_arms(rhs: &[Token]) -> Vec<&[Token]> {
    let slice = strip_parens_and_casts(rhs);
    if slice.len() >= 4
        && slice[0].text == "_Generic"
        && slice[1].text == "("
        && matching(slice, 1, "(", ")") == Some(slice.len() - 1)
    {
        let args = split_call_args(&slice[2..slice.len() - 1]);
        if args.len() < 2 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for assoc in &args[1..] {
            let mut depth = 0usize;
            let mut colon = None;
            for (idx, tok) in assoc.iter().enumerate() {
                match tok.text.as_str() {
                    "(" | "[" => depth += 1,
                    ")" | "]" => depth = depth.saturating_sub(1),
                    ":" if depth == 0 => {
                        colon = Some(idx);
                        break;
                    }
                    _ => {}
                }
            }
            if let Some(c) = colon
                && c + 1 < assoc.len()
            {
                out.push(strip_parens_and_casts(&assoc[c + 1..]));
            } else {
                return Vec::new();
            }
        }
        return out;
    }
    vec![slice]
}

fn split_direct_call(slice: &[Token]) -> Option<(&str, Vec<&[Token]>)> {
    if slice.len() >= 3
        && is_ident(&slice[0].text)
        && slice[1].text == "("
        && matching(slice, 1, "(", ")") == Some(slice.len() - 1)
    {
        Some((
            slice[0].text.as_str(),
            split_call_args(&slice[2..slice.len() - 1]),
        ))
    } else {
        None
    }
}

/// Return true when `for`-loop init sets `var` to `0` (including chained
/// assignments like `i = n = j = 0`).
fn init_sets_var_to_zero(init: &[Token], var: &str) -> bool {
    if init.last().is_none_or(|t| t.text != "0") {
        return false;
    }
    init.windows(2)
        .any(|w| w[0].text == var && w[1].text == "=")
}

/// Detect unsigned pointer prefixes validated by a Pass-1 loop over `0..idx_var`:
/// every element is either skipped by an equality guard `ptr[idx_var] == C`
/// with `0 <= C <= B` or passes an early-return guard `if (ptr[idx_var] > B || ...) return ...;`.
fn detect_validated_ptr_prefixes(
    body: &[Token],
    idx_var: &str,
    ptr_elem_types: &BTreeMap<String, IndexRefinement>,
    defines: &BTreeMap<String, i128>,
    line_char_literals: &BTreeMap<usize, Vec<i128>>,
) -> Vec<(String, i128)> {
    let mut out = Vec::new();
    for (ptr, elem_ref) in ptr_elem_types {
        if elem_ref.lo != Some(0) {
            continue;
        }
        // Fail-closed: `ptr` itself must not be mutated in Pass 1.
        if block_mutates_var(body, ptr) {
            continue;
        }
        // Locate an early-return guard `if (ptr[idx_var] > B || ...) return ...;`.
        let mut bound_hi: Option<i128> = None;
        let mut i = 0usize;
        while i < body.len() {
            if body[i].text == "if"
                && body.get(i + 1).is_some_and(|t| t.text == "(")
                && let Some(close_cond) = matching(body, i + 1, "(", ")")
            {
                let cond = &body[i + 2..close_cond];
                let then_end = find_stmt_end(body, close_cond + 1);
                let then_slice = &body[close_cond + 1..then_end];
                if stmt_always_returns(then_slice)
                    && let Some(b) = extract_elem_upper_guard(cond, ptr, idx_var, defines)
                {
                    bound_hi = Some(bound_hi.map_or(b, |prev| prev.min(b)));
                }
                i = then_end;
                continue;
            }
            i += 1;
        }
        let Some(b) = bound_hi else {
            continue;
        };
        if b < 0 {
            continue;
        }
        // Verify every `continue` and inner `while` advancing `idx_var` only
        // skips elements with `ptr[idx_var] == C` where `0 <= C <= b`.
        if all_skips_bounded_by(body, ptr, idx_var, b, defines, line_char_literals) {
            out.push((ptr.clone(), b));
        }
    }
    out
}

fn stmt_always_returns(stmt: &[Token]) -> bool {
    let inner = if stmt.first().is_some_and(|t| t.text == "{")
        && matching(stmt, 0, "{", "}") == Some(stmt.len() - 1)
    {
        &stmt[1..stmt.len() - 1]
    } else {
        stmt
    };
    inner.first().is_some_and(|t| t.text == "return")
}

/// Extract `B` from a top-level disjunct `ptr[idx_var] > B` or `ptr[idx_var] >= B + 1`.
fn extract_elem_upper_guard(
    cond: &[Token],
    ptr: &str,
    idx_var: &str,
    defines: &BTreeMap<String, i128>,
) -> Option<i128> {
    let mut slice = cond;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    // Split on top-level `||`: any disjunct `ptr[idx] > B` implies the whole
    // `if` returns when `ptr[idx] > B`.
    let mut depth = 0usize;
    for idx in 0..slice.len().saturating_sub(1) {
        match slice[idx].text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "|" if depth == 0 && slice[idx + 1].text == "|" => {
                return extract_elem_upper_guard(&slice[..idx], ptr, idx_var, defines).or_else(
                    || extract_elem_upper_guard(&slice[idx + 2..], ptr, idx_var, defines),
                );
            }
            _ => {}
        }
    }
    if slice.len() >= 6
        && slice[0].text == ptr
        && slice[1].text == "["
        && slice[2].text == idx_var
        && slice[3].text == "]"
    {
        if slice[4].text == ">" && slice.get(5).is_some_and(|t| t.text == "=") {
            return eval_const_expr(&slice[6..], defines).and_then(|v| v.checked_sub(1));
        }
        if slice[4].text == ">" && slice.get(5).is_none_or(|t| t.text != "=") {
            return eval_const_expr(&slice[5..], defines);
        }
    }
    None
}

/// Verify that every `continue` statement and every inner `while` advancing
/// `idx_var` in `body` is guarded by `ptr[idx_var] == C` with `0 <= C <= bound`.
fn all_skips_bounded_by(
    body: &[Token],
    ptr: &str,
    idx_var: &str,
    bound: i128,
    defines: &BTreeMap<String, i128>,
    line_char_literals: &BTreeMap<usize, Vec<i128>>,
) -> bool {
    let inner = if body.first().is_some_and(|t| t.text == "{")
        && matching(body, 0, "{", "}") == Some(body.len() - 1)
    {
        &body[1..body.len() - 1]
    } else {
        body
    };
    let mut i = 0usize;
    while i < inner.len() {
        match inner[i].text.as_str() {
            "if" if inner.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_cond) = matching(inner, i + 1, "(", ")") {
                    let cond = &inner[i + 2..close_cond];
                    let then_end = find_stmt_end(inner, close_cond + 1);
                    let then_slice = &inner[close_cond + 1..then_end];
                    if then_slice.iter().any(|t| t.text == "continue")
                        && !cond_implies_elem_le(
                            cond,
                            ptr,
                            idx_var,
                            bound,
                            defines,
                            line_char_literals,
                        )
                    {
                        return false;
                    }
                    i = then_end;
                    continue;
                }
            }
            "while" if inner.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_cond) = matching(inner, i + 1, "(", ")") {
                    let cond = &inner[i + 2..close_cond];
                    let w_end = find_stmt_end(inner, close_cond + 1);
                    let w_body = &inner[close_cond + 1..w_end];
                    if block_mutates_var(w_body, idx_var)
                        && !cond_implies_elem_le(
                            cond,
                            ptr,
                            idx_var,
                            bound,
                            defines,
                            line_char_literals,
                        )
                    {
                        return false;
                    }
                    i = w_end;
                    continue;
                }
            }
            "continue" => return false,
            _ => {}
        }
        i += 1;
    }
    true
}

/// True when `cond` (possibly a `&&` conjunction) contains `ptr[idx_var] == C`
/// with `0 <= C <= bound`.
fn cond_implies_elem_le(
    cond: &[Token],
    ptr: &str,
    idx_var: &str,
    bound: i128,
    defines: &BTreeMap<String, i128>,
    line_char_literals: &BTreeMap<usize, Vec<i128>>,
) -> bool {
    let mut slice = cond;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    let mut depth = 0usize;
    for idx in 0..slice.len().saturating_sub(1) {
        match slice[idx].text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "&" if depth == 0 && slice[idx + 1].text == "&" => {
                return cond_implies_elem_le(
                    &slice[..idx],
                    ptr,
                    idx_var,
                    bound,
                    defines,
                    line_char_literals,
                ) || cond_implies_elem_le(
                    &slice[idx + 2..],
                    ptr,
                    idx_var,
                    bound,
                    defines,
                    line_char_literals,
                );
            }
            _ => {}
        }
    }
    if slice.len() >= 7
        && slice[0].text == ptr
        && slice[1].text == "["
        && slice[2].text == idx_var
        && slice[3].text == "]"
        && slice[4].text == "="
        && slice[5].text == "="
    {
        if let Some(val) = eval_const_expr(&slice[6..], defines) {
            return val >= 0 && val <= bound;
        }
        if slice.len() == 7
            && slice[6].text == "__qcore_literal__"
            && let Some(vals) = line_char_literals.get(&slice[6].line)
        {
            return !vals.is_empty() && vals.iter().all(|&v| v >= 0 && v <= bound);
        }
    }
    false
}

/// Extract per-line C character literal byte values from raw source (1-indexed),
/// returning `256` (fail-closed out-of-ASCII) for any unrecognized escape.
fn extract_char_literals_by_line(source: &str) -> BTreeMap<usize, Vec<i128>> {
    let mut out: BTreeMap<usize, Vec<i128>> = BTreeMap::new();
    let bytes = source.as_bytes();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            line += 1;
            i += 1;
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
        } else if bytes[i] == b'\'' {
            let start = i;
            let lit_line = line;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == b'\'' {
                    i += 1;
                    break;
                } else {
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
            let val = source
                .get(start..i)
                .and_then(parse_c_int_literal)
                .unwrap_or(256);
            out.entry(lit_line).or_default().push(val);
        } else {
            i += 1;
        }
    }
    out
}

/// Match a Pass-2 decode loop `for (...; len_var > 0; len_var--, ptr++)`
/// consuming a validated prefix `ptr -> (len_var, max_hi)` with no mutations to
/// `ptr` or `len_var` in the loop body.
fn match_pass2_validated_ptr_loop(
    cond: &[Token],
    step: &[Token],
    body: &[Token],
    validated: &BTreeMap<String, (String, i128)>,
) -> Option<(String, i128)> {
    // Match `len_var > 0` or `len_var != 0`.
    let len_var = if (cond.len() == 3
        && is_ident(&cond[0].text)
        && cond[1].text == ">"
        && cond[2].text == "0")
        || (cond.len() == 4
            && is_ident(&cond[0].text)
            && cond[1].text == "!"
            && cond[2].text == "="
            && cond[3].text == "0")
    {
        cond[0].text.as_str()
    } else {
        return None;
    };
    let step_parts = split_call_args(step);
    let has_len_dec = step_parts.iter().any(|p| {
        p.len() == 3
            && ((p[0].text == len_var && p[1].text == "-" && p[2].text == "-")
                || (p[0].text == "-" && p[1].text == "-" && p[2].text == len_var))
    });
    if !has_len_dec || block_mutates_var(body, len_var) {
        return None;
    }
    for (ptr, (v_len, max_hi)) in validated {
        if v_len != len_var {
            continue;
        }
        let has_ptr_inc = step_parts.iter().any(|p| {
            p.len() == 3
                && ((p[0].text == *ptr && p[1].text == "+" && p[2].text == "+")
                    || (p[0].text == "+" && p[1].text == "+" && p[2].text == *ptr))
        });
        if has_ptr_inc && !block_mutates_var(body, ptr) {
            return Some((ptr.clone(), *max_hi));
        }
    }
    None
}

/// Evaluate a constant upper/lower bound appearing in a comparison (`N`, `sizeof(arr)`, etc.).
fn eval_bound_const(
    expr: &[Token],
    state: &FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) -> Option<i128> {
    let r = eval_index_expr(expr, state, defines, contracts);
    match (r.lo, r.hi) {
        (Some(lo), Some(hi)) if lo == hi => Some(lo),
        _ => None,
    }
}

/// True when `expr` is an unsigned `size_t` expression built from `sizeof(...)`
/// (with optional constant `+ K` or `- K` within the `sizeof` value).
/// By C11 §6.3.1.8 (usual arithmetic conversions), comparing a signed integer
/// against an unsigned `size_t` value `< B` or `<= B` (where `B <= i64::MAX`)
/// converts negative values to huge unsigned values `> B`, so the comparison
/// holding implies the signed operand is also `>= 0`.
fn is_unsigned_size_expr(
    expr: &[Token],
    arrays: &BTreeMap<String, ArrayDecl>,
    defines: &BTreeMap<String, i128>,
) -> bool {
    let mut slice = expr;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    if let Some((val, consumed)) = eval_sizeof_const(slice, arrays) {
        if consumed == slice.len() {
            return val >= 0 && val <= i128::from(i64::MAX);
        }
        if consumed + 2 <= slice.len() {
            let op = slice[consumed].text.as_str();
            if let Some(rhs) = eval_const_expr(&slice[consumed + 1..], defines) {
                if op == "-" && rhs >= 0 && rhs <= val {
                    return (val - rhs) <= i128::from(i64::MAX);
                }
                if op == "+" && rhs >= 0 {
                    return val
                        .checked_add(rhs)
                        .is_some_and(|v| v <= i128::from(i64::MAX));
                }
            }
        }
    }
    false
}

/// True when `tokens` is a C null pointer constant (`NULL`, `0`, or `((void *)0)`
/// as expanded by Clang `-E`).
fn is_null_literal(tokens: &[Token]) -> bool {
    let mut slice = tokens;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    if slice.len() == 1 && matches!(slice[0].text.as_str(), "NULL" | "0") {
        return true;
    }
    // `(void *) 0`
    slice.len() == 5
        && slice[0].text == "("
        && slice[1].text == "void"
        && slice[2].text == "*"
        && slice[3].text == ")"
        && slice[4].text == "0"
}

/// Narrow `state` assuming `cond` evaluates to `truth`.
fn narrow_state_by_condition(
    cond: &[Token],
    truth: bool,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) {
    let mut slice = cond;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    if slice.is_empty() {
        return;
    }

    // Conjunction `A && B` (when `truth == true`) or disjunction `A || B` (when `truth == false`,
    // via De Morgan: `!(A || B) == !A && !B`).
    let (op0, op1) = if truth { ("&", "&") } else { ("|", "|") };
    let mut depth = 0usize;
    for i in 0..slice.len().saturating_sub(1) {
        if slice[i].text == "(" {
            depth += 1;
        } else if slice[i].text == ")" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && slice[i].text == op0 && slice[i + 1].text == op1 {
            narrow_state_by_condition(&slice[..i], truth, state, defines, contracts);
            narrow_state_by_condition(&slice[i + 2..], truth, state, defines, contracts);
            return;
        }
    }

    // Bare pointer truthiness (`if (p)` / `if (!p)`).
    if slice.len() == 1 && is_ident(&slice[0].text) && truth {
        state.non_null_ptrs.insert(slice[0].text.clone());
        return;
    }
    if slice.len() == 2 && slice[0].text == "!" && is_ident(&slice[1].text) && !truth {
        state.non_null_ptrs.insert(slice[1].text.clone());
        return;
    }

    // Single comparison `var <op> bound` (or `bound <op> var`).
    let mut depth = 0usize;
    for i in 0..slice.len() {
        if slice[i].text == "(" {
            depth += 1;
        } else if slice[i].text == ")" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && i > 0 {
            let (op, op_len) = match (
                slice[i].text.as_str(),
                slice.get(i + 1).map(|t| t.text.as_str()),
            ) {
                ("<", Some("=")) => ("<=", 2),
                (">", Some("=")) => (">=", 2),
                ("=", Some("=")) => ("==", 2),
                ("!", Some("=")) => ("!=", 2),
                ("<", _) => ("<", 1),
                (">", _) if slice[i - 1].text != "-" => (">", 1),
                _ => continue,
            };
            let lhs = &slice[..i];
            let rhs = &slice[i + op_len..];
            let eff_op = if truth {
                op
            } else {
                match op {
                    "<" => ">=",
                    "<=" => ">",
                    ">" => "<=",
                    ">=" => "<",
                    "==" => "!=",
                    "!=" => "==",
                    _ => return,
                }
            };
            if let Some(lhs_key) = extract_path_key(lhs) {
                if eff_op == "!=" && lhs.len() == 1 && is_null_literal(rhs) {
                    state.non_null_ptrs.insert(lhs[0].text.clone());
                }
                let rhs_ref = eval_index_expr(rhs, state, defines, contracts);
                let rhs_is_size_t = is_unsigned_size_expr(rhs, &state.arrays, defines);
                let default_base = elem_base_refinement_for_path(&lhs_key, state)
                    .or_else(|| field_base_refinement_for_path(&lhs_key, state))
                    .unwrap_or_else(IndexRefinement::top);
                let entry = state.vars.entry(lhs_key).or_insert(default_base);
                match eff_op {
                    "<" => {
                        if let Some(hi) = rhs_ref.hi {
                            *entry = entry.narrow_lt(hi);
                            if rhs_is_size_t {
                                *entry = entry.narrow_ge(0);
                            }
                        }
                    }
                    "<=" => {
                        if let Some(hi) = rhs_ref.hi {
                            *entry = entry.narrow_le(hi);
                            if rhs_is_size_t {
                                *entry = entry.narrow_ge(0);
                            }
                        }
                    }
                    ">" => {
                        if let Some(lo) = rhs_ref.lo {
                            *entry = entry.narrow_gt(lo);
                        }
                    }
                    ">=" => {
                        if let Some(lo) = rhs_ref.lo {
                            *entry = entry.narrow_ge(lo);
                        }
                    }
                    "==" => {
                        if let (Some(lo), Some(hi)) = (rhs_ref.lo, rhs_ref.hi)
                            && lo == hi
                        {
                            *entry = IndexRefinement::exact(lo);
                        }
                    }
                    _ => {}
                }
            } else if lhs.len() >= 3
                && let Some(op_idx) = lhs
                    .iter()
                    .rposition(|t| t.text == "-" || t.text == "+")
                    .filter(|&p| p > 0 && p + 1 < lhs.len())
                && let Some(base_key) = extract_path_key(&lhs[..op_idx])
                && let Some(k) = eval_const_expr(&lhs[op_idx + 1..], defines)
            {
                // Shifted comparison `x - K < B` <=> `x < B + K`, `x + K < B` <=> `x < B - K`.
                let shift = if lhs[op_idx].text == "-" { k } else { -k };
                let rhs_ref = eval_index_expr(rhs, state, defines, contracts);
                let entry = state
                    .vars
                    .entry(base_key)
                    .or_insert_with(IndexRefinement::top);
                match eff_op {
                    "<" => {
                        if let Some(hi) = rhs_ref.hi.and_then(|h| h.checked_add(shift)) {
                            *entry = entry.narrow_lt(hi);
                        }
                    }
                    "<=" => {
                        if let Some(hi) = rhs_ref.hi.and_then(|h| h.checked_add(shift)) {
                            *entry = entry.narrow_le(hi);
                        }
                    }
                    ">" => {
                        if let Some(lo) = rhs_ref.lo.and_then(|l| l.checked_add(shift)) {
                            *entry = entry.narrow_gt(lo);
                        }
                    }
                    ">=" => {
                        if let Some(lo) = rhs_ref.lo.and_then(|l| l.checked_add(shift)) {
                            *entry = entry.narrow_ge(lo);
                        }
                    }
                    _ => {}
                }
            } else if eff_op == "!="
                && is_null_literal(rhs)
                && lhs.len() >= 3
                && lhs[0].text == "realpath"
                && lhs[1].text == "("
                && matching(lhs, 1, "(", ")") == Some(lhs.len() - 1)
            {
                // `realpath(path, resolved) != NULL` (or fall-through after `== NULL`)
                // guarantees `resolved` is NUL-terminated.
                let args = split_call_args(&lhs[2..lhs.len() - 1]);
                if let Some(dst) = args.get(1)
                    && dst.len() == 1
                    && is_ident(&dst[0].text)
                    && state
                        .arrays
                        .get(&dst[0].text)
                        .is_some_and(|d| d.is_byte_elem && d.extent >= 1)
                {
                    state.nul_terminated.insert(dst[0].text.clone());
                }
            } else if let Some(rhs_key) = extract_path_key(rhs) {
                if eff_op == "!=" && rhs.len() == 1 && is_null_literal(lhs) {
                    state.non_null_ptrs.insert(rhs[0].text.clone());
                }
                let lhs_ref = eval_index_expr(lhs, state, defines, contracts);
                let lhs_is_size_t = is_unsigned_size_expr(lhs, &state.arrays, defines);
                let default_base = elem_base_refinement_for_path(&rhs_key, state)
                    .or_else(|| field_base_refinement_for_path(&rhs_key, state))
                    .unwrap_or_else(IndexRefinement::top);
                let entry = state.vars.entry(rhs_key).or_insert(default_base);
                match eff_op {
                    "<" => {
                        if let Some(lo) = lhs_ref.lo {
                            *entry = entry.narrow_gt(lo);
                        }
                    }
                    "<=" => {
                        if let Some(lo) = lhs_ref.lo {
                            *entry = entry.narrow_ge(lo);
                        }
                    }
                    ">" => {
                        if let Some(hi) = lhs_ref.hi {
                            *entry = entry.narrow_lt(hi);
                            if lhs_is_size_t {
                                *entry = entry.narrow_ge(0);
                            }
                        }
                    }
                    ">=" => {
                        if let Some(hi) = lhs_ref.hi {
                            *entry = entry.narrow_le(hi);
                            if lhs_is_size_t {
                                *entry = entry.narrow_ge(0);
                            }
                        }
                    }
                    "==" => {
                        if let (Some(lo), Some(hi)) = (lhs_ref.lo, lhs_ref.hi)
                            && lo == hi
                        {
                            *entry = IndexRefinement::exact(lo);
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
    }
}

fn block_always_exits_function(tokens: &[Token]) -> bool {
    let mut inner = tokens;
    if inner.len() >= 2
        && inner[0].text == "{"
        && matching(inner, 0, "{", "}") == Some(inner.len() - 1)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let mut depth = 0usize;
    for tok in inner {
        if tok.text == "{" {
            depth += 1;
        } else if tok.text == "}" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && matches!(tok.text.as_str(), "return" | "goto") {
            return true;
        }
    }
    false
}

/// True when `tokens` terminates the enclosing sequential block via `break` or
/// `continue` without mutating any local variables (so narrowing the
/// fall-through state by `!cond` is sound without losing loop-exit assignments).
fn block_is_pure_loop_exit(tokens: &[Token]) -> bool {
    let mut inner = tokens;
    if inner.len() >= 2
        && inner[0].text == "{"
        && matching(inner, 0, "{", "}") == Some(inner.len() - 1)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let mut depth = 0usize;
    let mut has_loop_exit = false;
    for (idx, tok) in inner.iter().enumerate() {
        if tok.text == "{" {
            depth += 1;
        } else if tok.text == "}" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            if tok.text == "="
                && inner.get(idx + 1).is_none_or(|t| t.text != "=")
                && inner
                    .get(idx.saturating_sub(1))
                    .is_none_or(|t| !matches!(t.text.as_str(), "=" | "!" | "<" | ">"))
            {
                return false;
            }
            if matches!(tok.text.as_str(), "break" | "continue") {
                has_loop_exit = true;
            }
        }
    }
    has_loop_exit
}

/// True when `tokens` contains a `break` at loop level (outside nested loops/switches).
fn block_has_top_level_break(tokens: &[Token]) -> bool {
    let mut inner = tokens;
    if inner.len() >= 2
        && inner[0].text == "{"
        && matching(inner, 0, "{", "}") == Some(inner.len() - 1)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let mut i = 0usize;
    while i < inner.len() {
        match inner[i].text.as_str() {
            "for" | "while" | "switch" if inner.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close) = matching(inner, i + 1, "(", ")") {
                    i = find_stmt_end(inner, close + 1);
                    continue;
                }
            }
            "do" => {
                let body_end = find_stmt_end(inner, i + 1);
                if inner.get(body_end).is_some_and(|t| t.text == "while")
                    && inner.get(body_end + 1).is_some_and(|t| t.text == "(")
                    && let Some(close) = matching(inner, body_end + 1, "(", ")")
                {
                    i = if inner.get(close + 1).is_some_and(|t| t.text == ";") {
                        close + 2
                    } else {
                        close + 1
                    };
                    continue;
                }
            }
            "break" => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

/// True when `tokens` assigns to or increments/decrements `var`.
fn block_mutates_var(tokens: &[Token], var: &str) -> bool {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.text != var {
            continue;
        }
        let next = tokens.get(idx + 1).map(|t| t.text.as_str());
        let next2 = tokens.get(idx + 2).map(|t| t.text.as_str());
        let prev = idx
            .checked_sub(1)
            .and_then(|p| tokens.get(p))
            .map(|t| t.text.as_str());
        let prev2 = idx
            .checked_sub(2)
            .and_then(|p| tokens.get(p))
            .map(|t| t.text.as_str());
        if (next == Some("=") && next2 != Some("="))
            || (matches!(next, Some("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"))
                && next2 == Some("="))
            || (next == Some("+") && next2 == Some("+"))
            || (next == Some("-") && next2 == Some("-"))
            || (prev == Some("+") && prev2 == Some("+"))
            || (prev == Some("-") && prev2 == Some("-"))
        {
            return true;
        }
    }
    false
}

/// Returns `Some(max_per_iter)` when every mutation of `var` inside `tokens` is
/// a unit increment (`var++` or `++var`) outside nested loops, taking the max
/// across mutually exclusive `if / else` branches. Returns `None` if `var` is
/// mutated in any other way (decrement, assignment, compound op, or inside a
/// nested loop).
fn count_unit_increments_only(tokens: &[Token], var: &str) -> Option<usize> {
    let mut inner = tokens;
    if inner.len() >= 2
        && inner[0].text == "{"
        && matching(inner, 0, "{", "}") == Some(inner.len() - 1)
    {
        inner = &inner[1..inner.len() - 1];
    }
    let mut count = 0usize;
    let mut idx = 0usize;
    while idx < inner.len() {
        // Branching `if (cond) then_stmt [else else_stmt]`: take max across branches.
        if inner[idx].text == "if"
            && inner.get(idx + 1).is_some_and(|t| t.text == "(")
            && let Some(close_p) = matching(inner, idx + 1, "(", ")")
        {
            let cond_inc = count_unit_increments_only(&inner[idx + 2..close_p], var)?;
            let then_start = close_p + 1;
            let then_end = find_stmt_end(inner, then_start);
            let then_inc = count_unit_increments_only(&inner[then_start..then_end], var)?;
            if inner.get(then_end).is_some_and(|t| t.text == "else") {
                let else_start = then_end + 1;
                let else_end = find_stmt_end(inner, else_start);
                let else_inc = count_unit_increments_only(&inner[else_start..else_end], var)?;
                count += cond_inc + then_inc.max(else_inc);
                idx = else_end;
            } else {
                count += cond_inc + then_inc;
                idx = then_end;
            }
            continue;
        }
        // Any mutation inside a nested loop is not bounded by 1 per outer iteration.
        if matches!(inner[idx].text.as_str(), "for" | "while")
            && inner.get(idx + 1).is_some_and(|t| t.text == "(")
            && let Some(close) = matching(inner, idx + 1, "(", ")")
        {
            let end = find_stmt_end(inner, close + 1);
            if block_mutates_var(&inner[idx..end], var) {
                return None;
            }
            idx = end;
            continue;
        }
        if inner[idx].text == "do" {
            let body_end = find_stmt_end(inner, idx + 1);
            if block_mutates_var(&inner[idx..body_end], var) {
                return None;
            }
            idx = body_end;
            continue;
        }
        if inner[idx].text == var {
            let next = inner.get(idx + 1).map(|t| t.text.as_str());
            let next2 = inner.get(idx + 2).map(|t| t.text.as_str());
            let prev = idx
                .checked_sub(1)
                .and_then(|p| inner.get(p))
                .map(|t| t.text.as_str());
            let prev2 = idx
                .checked_sub(2)
                .and_then(|p| inner.get(p))
                .map(|t| t.text.as_str());
            if (next == Some("+") && next2 == Some("+"))
                || (prev == Some("+") && prev2 == Some("+"))
            {
                count += 1;
            } else if (next == Some("=") && next2 != Some("="))
                || (matches!(next, Some("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"))
                    && next2 == Some("="))
                || (next == Some("-") && next2 == Some("-"))
                || (prev == Some("-") && prev2 == Some("-"))
            {
                return None;
            }
        }
        idx += 1;
    }
    Some(count)
}

/// True when `tokens` mutates `var` via a self-dependent update (`++`, `--`,
/// compound assignment `+=`/`-=`, or `var = ... var ...`). Non-recursive
/// assignments like `time_field = i;` return `false`.
fn block_has_recursive_mutation(tokens: &[Token], var: &str) -> bool {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.text != var {
            continue;
        }
        let next = tokens.get(idx + 1).map(|t| t.text.as_str());
        let next2 = tokens.get(idx + 2).map(|t| t.text.as_str());
        let prev = idx
            .checked_sub(1)
            .and_then(|p| tokens.get(p))
            .map(|t| t.text.as_str());
        let prev2 = idx
            .checked_sub(2)
            .and_then(|p| tokens.get(p))
            .map(|t| t.text.as_str());
        if (matches!(next, Some("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"))
            && next2 == Some("="))
            || (next == Some("+") && next2 == Some("+"))
            || (next == Some("-") && next2 == Some("-"))
            || (prev == Some("+") && prev2 == Some("+"))
            || (prev == Some("-") && prev2 == Some("-"))
        {
            return true;
        }
        if next == Some("=") && next2 != Some("=") {
            let end = find_stmt_end(tokens, idx);
            if tokens[idx + 2..end].iter().any(|t| t.text == var) {
                return true;
            }
        }
    }
    false
}

/// Update `state.nul_terminated` for direct buffer-writing calls in `stmt`.
fn update_nul_termination_from_stmt(
    stmt: &[Token],
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) {
    for idx in 0..stmt.len().saturating_sub(2) {
        if !is_ident(&stmt[idx].text) || stmt[idx + 1].text != "(" {
            continue;
        }
        let Some(close) = matching(stmt, idx + 1, "(", ")") else {
            continue;
        };
        let callee = stmt[idx].text.as_str();
        let args = split_call_args(&stmt[idx + 2..close]);
        let dst_arg_idx = if callee == "realpath" { 1 } else { 0 };
        let dst_ident = args
            .get(dst_arg_idx)
            .filter(|a| a.len() == 1 && is_ident(&a[0].text))
            .map(|a| a[0].text.clone());
        let Some(arr_name) = dst_ident else {
            continue;
        };
        let Some(decl) = state.arrays.get(&arr_name).cloned() else {
            continue;
        };
        if !decl.is_byte_elem || decl.extent == 0 {
            continue;
        }
        match callee {
            "memset" if args.len() == 3 => {
                let fill = eval_const_expr(args[1], defines);
                let len = eval_bound_const(args[2], state, defines, contracts);
                if fill == Some(0) && len == Some(i128::from(decl.extent)) {
                    state.nul_terminated.insert(arr_name);
                } else {
                    state.nul_terminated.remove(&arr_name);
                }
            }
            "fgets" if args.len() == 3 => {
                if let Some(n) = eval_bound_const(args[1], state, defines, contracts)
                    && n >= 1
                    && n <= i128::from(decl.extent)
                {
                    state.nul_terminated.insert(arr_name);
                } else {
                    state.nul_terminated.remove(&arr_name);
                }
            }
            "snprintf" if args.len() >= 3 => {
                // C11 §7.21.6.5: `snprintf(arr, n, ...)` always NUL-terminates within `n` bytes
                // whenever `1 <= n <= sizeof(arr)`. (Return value itself can still exceed `n`.)
                if let Some(n) = eval_bound_const(args[1], state, defines, contracts)
                    && n >= 1
                    && n <= i128::from(decl.extent)
                {
                    state.nul_terminated.insert(arr_name);
                } else {
                    state.nul_terminated.remove(&arr_name);
                }
            }
            "realpath" if args.len() == 2 => {
                // POSIX `realpath(path, resolved)` NUL-terminates `resolved` on success.
                state.nul_terminated.insert(arr_name);
            }
            "strncpy" if args.len() == 3 => {
                // `strncpy(arr, src, n)` preserves NUL-termination if `arr` was
                // already NUL-terminated at `arr[extent - 1]` and `n <= extent - 1`.
                let n_ref = eval_index_expr(args[2], state, defines, contracts);
                if !(state.nul_terminated.contains(&arr_name)
                    && n_ref.hi.is_some_and(|h| h < i128::from(decl.extent)))
                {
                    state.nul_terminated.remove(&arr_name);
                }
            }
            "memcpy" | "memmove" | "strcpy" | "sprintf" | "strcat" | "strncat" | "read"
            | "fread" => {
                state.nul_terminated.remove(&arr_name);
            }
            _ => {}
        }
    }
    // Direct subscript write `arr[idx] = rhs;` invalidates `nul_terminated`
    // unless `rhs` is `0` / `'\0'` or `idx` is provably `< extent - 1`.
    if let Some(eq) = stmt.iter().position(|t| t.text == "=")
        && stmt.get(eq + 1).is_none_or(|t| t.text != "=")
        && eq >= 4
        && is_ident(&stmt[0].text)
        && stmt[1].text == "["
        && matching(stmt, 1, "[", "]") == Some(eq - 1)
        && let Some(decl) = state.arrays.get(&stmt[0].text).cloned()
        && state.nul_terminated.contains(&stmt[0].text)
    {
        let rhs = &stmt[eq + 1..];
        let writes_nul = (rhs.len() == 1 && (rhs[0].text == "0" || rhs[0].text == "'\\0'"))
            || eval_const_expr(rhs, defines) == Some(0);
        if !writes_nul {
            let idx_ref = eval_index_expr(&stmt[2..eq - 1], state, defines, contracts);
            if !idx_ref.hi.is_some_and(|h| h < i128::from(decl.extent) - 1) {
                state.nul_terminated.remove(&stmt[0].text);
            }
        }
    }
}

/// Try to parse a comma-separated scalar declaration list (`int a = 0, b = 1;`).
/// Returns `true` when handled.
fn try_parse_multi_scalar_decl(
    stmt: &[Token],
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) -> bool {
    // Must contain a top-level comma.
    let mut depth = 0usize;
    let mut has_top_comma = false;
    for tok in stmt {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                has_top_comma = true;
                break;
            }
            _ => {}
        }
    }
    if !has_top_comma {
        return false;
    }
    // Find leading type specifier prefix before the first declarator identifier.
    let mut type_end = 0usize;
    while type_end < stmt.len() {
        let t = stmt[type_end].text.as_str();
        if matches!(
            t,
            "const"
                | "volatile"
                | "static"
                | "register"
                | "signed"
                | "unsigned"
                | "short"
                | "long"
                | "int"
                | "char"
                | "size_t"
                | "ssize_t"
                | "ptrdiff_t"
                | "int8_t"
                | "int16_t"
                | "int32_t"
                | "int64_t"
                | "uint8_t"
                | "uint16_t"
                | "uint32_t"
                | "uint64_t"
                | "intptr_t"
                | "uintptr_t"
                | "u_int"
                | "u_long"
                | "u32"
                | "u64"
        ) {
            type_end += 1;
        } else {
            break;
        }
    }
    if type_end == 0 || type_end >= stmt.len() {
        return false;
    }
    let type_tokens: Vec<&str> = stmt[..type_end].iter().map(|t| t.text.as_str()).collect();
    let Some(base) = base_refinement_for_type(&type_tokens) else {
        return false;
    };
    let declarators = split_call_args(&stmt[type_end..]);
    if declarators.len() < 2 {
        return false;
    }
    for decl in declarators {
        if decl.is_empty() || !is_ident(&decl[0].text) {
            continue;
        }
        let name = decl[0].text.clone();
        state.base_types.insert(name.clone(), base.clone());
        if decl.len() >= 3 && decl[1].text == "=" {
            let mut val = eval_index_expr(&decl[2..], state, defines, contracts);
            if base.lo == Some(0) && val.lo.is_none() {
                val = val.narrow_ge(0);
            }
            state.vars.insert(name, val);
        } else if decl.len() == 1 {
            state.vars.insert(name, base.clone());
        }
    }
    true
}

/// Check every `arr[idx]` subscript inside `tokens` where `arr` has a known
/// declared extent in `state.arrays`. Respects C11 §6.5.13/§6.5.14 short-circuit
/// evaluation for top-level `A && B` (narrowing `B` by `A == true`) and `A || B`
/// (narrowing `B` by `A == false`).
fn check_subscripts_in_expr(
    tokens: &[Token],
    unit_path: &str,
    function: &str,
    state: &FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    // Strip enclosing parens if the whole expression is parenthesized.
    let mut slice = tokens;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    // Split on top-level `||` first (lower precedence than `&&`), then `&&`.
    for &(op0, op1, rhs_truth) in &[("|", "|", false), ("&", "&", true)] {
        let mut depth = 0usize;
        for idx in 0..slice.len().saturating_sub(1) {
            match slice[idx].text.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ if depth == 0 && slice[idx].text == op0 && slice[idx + 1].text == op1 => {
                    let lhs = &slice[..idx];
                    let rhs = &slice[idx + 2..];
                    check_subscripts_in_expr(
                        lhs, unit_path, function, state, defines, contracts, report,
                    );
                    let mut rhs_state = state.clone();
                    narrow_state_by_condition(lhs, rhs_truth, &mut rhs_state, defines, contracts);
                    check_subscripts_in_expr(
                        rhs, unit_path, function, &rhs_state, defines, contracts, report,
                    );
                    return;
                }
                _ => {}
            }
        }
    }

    let tokens = slice;
    let mut i = 0usize;
    while i < tokens.len() {
        // Skip `sizeof(...)` — operands are never evaluated at runtime.
        if tokens[i].text == "sizeof"
            && tokens.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close) = matching(tokens, i + 1, "(", ")")
        {
            i = close + 1;
            continue;
        }
        // Skip member accesses `x->arr[i]` / `x.arr[i]` (different namespace from local `arr`).
        let is_member = (i >= 2 && tokens[i - 2].text == "-" && tokens[i - 1].text == ">")
            || (i >= 1 && tokens[i - 1].text == ".");
        if !is_member
            && is_ident(&tokens[i].text)
            && tokens.get(i + 1).is_some_and(|t| t.text == "[")
            && let Some(close) = matching(tokens, i + 1, "[", "]")
            && let Some(decl) = state.arrays.get(&tokens[i].text)
        {
            // ISO C §6.5.6p8: `&arr[N]` (one-past-the-end address without dereference
            // or further member/subscript projection) is well-defined for `0 <= idx <= N`.
            let is_pure_addr_of = i >= 1
                && tokens[i - 1].text == "&"
                && !(i >= 2 && tokens[i - 2].text == "&")
                && !tokens.get(close + 1).is_some_and(|t| {
                    matches!(t.text.as_str(), "." | "[")
                        || (t.text == "-" && tokens.get(close + 2).is_some_and(|t2| t2.text == ">"))
                });
            let effective_extent = if is_pure_addr_of {
                decl.extent.saturating_add(1)
            } else {
                decl.extent
            };
            let idx_tokens = &tokens[i + 2..close];
            let idx_ref = eval_index_expr(idx_tokens, state, defines, contracts);
            let verdict = if let (Some(lo), Some(hi)) = (idx_ref.lo, idx_ref.hi)
                && lo > hi
            {
                // Empty/contradictory refinement from an unmodeled branch -> fail-closed Unknown.
                RefinementVerdict::Unknown
            } else {
                idx_ref.check_bounds(&ArrayExtent::Const(effective_extent))
            };
            report.checked_accesses += 1;
            report.verdict = report.verdict.join(verdict);
            let fn_verdict = report
                .function_verdicts
                .entry(function.to_owned())
                .or_insert(RefinementVerdict::Safe);
            *fn_verdict = fn_verdict.join(verdict);
            match verdict {
                RefinementVerdict::Safe => report.safe_accesses += 1,
                RefinementVerdict::Unknown => {
                    report.unknown_accesses += 1;
                    report.diagnostics.push(ArrayBoundsDiagnostic {
                        unit_path: unit_path.to_owned(),
                        function: function.to_owned(),
                        line: tokens[i].line,
                        array: tokens[i].text.clone(),
                        extent: decl.extent,
                        verdict,
                        index_summary: format_refinement(&idx_ref),
                        reason: format!(
                            "index into `{}[{}]` unproved ({})",
                            tokens[i].text,
                            decl.extent,
                            format_refinement(&idx_ref)
                        ),
                    });
                }
                RefinementVerdict::Unsafe => {
                    report.unsafe_accesses += 1;
                    report.diagnostics.push(ArrayBoundsDiagnostic {
                        unit_path: unit_path.to_owned(),
                        function: function.to_owned(),
                        line: tokens[i].line,
                        array: tokens[i].text.clone(),
                        extent: decl.extent,
                        verdict,
                        index_summary: format_refinement(&idx_ref),
                        reason: format!(
                            "out-of-bounds index into `{}[{}]` ({})",
                            tokens[i].text,
                            decl.extent,
                            format_refinement(&idx_ref)
                        ),
                    });
                }
            }
            // Also check any nested subscripts inside `idx_tokens`.
            check_subscripts_in_expr(
                idx_tokens, unit_path, function, state, defines, contracts, report,
            );
            i = close + 1;
            continue;
        }
        i += 1;
    }
}

fn format_refinement(r: &IndexRefinement) -> String {
    match (r.lo, r.hi) {
        (Some(lo), Some(hi)) if lo == hi => format!("exact {lo}"),
        (Some(lo), Some(hi)) => format!("[{lo}, {hi}]"),
        (Some(lo), None) => format!("[{lo}, +inf)"),
        (None, Some(hi)) => format!("(-inf, {hi}]"),
        (None, None) => "unconstrained".to_owned(),
    }
}

/// Try to parse a local fixed-size array declaration (`T arr[N];` or `T arr[N] = ...;`).
fn try_parse_array_decl(
    stmt: &[Token],
    defines: &BTreeMap<String, i128>,
) -> Option<(String, ArrayDecl, Option<usize>)> {
    let eq_or_end = stmt
        .iter()
        .position(|t| t.text == "=")
        .unwrap_or(stmt.len());
    let head = &stmt[..eq_or_end];
    let lbrack = head.iter().position(|t| t.text == "[")?;
    let rbrack = matching(head, lbrack, "[", "]")?;
    if lbrack < 2 || !is_ident(&head[lbrack - 1].text) {
        return None;
    }
    let type_tokens: Vec<&str> = head[..lbrack - 1].iter().map(|t| t.text.as_str()).collect();
    // Reject expressions like `a[i] = 1` where nothing before `a` is a type keyword/name.
    if type_tokens.is_empty()
        || type_tokens.iter().any(|t| {
            matches!(
                *t,
                "=" | "+"
                    | "-"
                    | "*"
                    | "/"
                    | "return"
                    | "if"
                    | "while"
                    | "for"
                    | "("
                    | ")"
                    | "{"
                    | "}"
                    | ";"
            )
        })
    {
        return None;
    }
    let name = head[lbrack - 1].text.clone();
    let extent = eval_const_extent(&head[lbrack + 1..rbrack], defines)?;
    let is_byte_elem = is_byte_elem_type(&type_tokens);
    let elem_refinement = base_refinement_for_type(&type_tokens);
    let init_start = (eq_or_end + 1 < stmt.len()).then_some(eq_or_end + 1);
    Some((
        name,
        ArrayDecl {
            extent,
            is_byte_elem,
            elem_refinement,
        },
        init_start,
    ))
}

fn analyze_simple_stmt(
    stmt: &[Token],
    unit_path: &str,
    function: &str,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    if stmt.is_empty() {
        return;
    }
    // 1. Fixed-size array declaration `T arr[N] [= init];`.
    if let Some((name, decl, init_start)) = try_parse_array_decl(stmt, defines) {
        state.arrays.insert(name, decl);
        report.checked_arrays += 1;
        if let Some(start) = init_start {
            check_subscripts_in_expr(
                &stmt[start..],
                unit_path,
                function,
                state,
                defines,
                contracts,
                report,
            );
        }
        return;
    }

    // 2. Check all subscripts in the statement under the current state.
    check_subscripts_in_expr(stmt, unit_path, function, state, defines, contracts, report);

    // 2a-pre. Any function call in the statement may mutate aliased memory, so
    //         conservatively invalidate cached dereference/subscript path bounds.
    let has_call = (0..stmt.len().saturating_sub(2)).any(|idx| {
        is_ident(&stmt[idx].text)
            && stmt[idx + 1].text == "("
            && matching(stmt, idx + 1, "(", ")").is_some()
    });
    if has_call {
        state.invalidate_all_mem_paths();
    }

    // 2a. During pass 1, record joined argument refinements for direct calls to
    //     intra-unit `static` functions.
    if let Some(ref collector) = state.static_call_args {
        for idx in 0..stmt.len().saturating_sub(2) {
            if is_ident(&stmt[idx].text)
                && stmt[idx + 1].text == "("
                && let Some(close) = matching(stmt, idx + 1, "(", ")")
                && state.static_helpers.contains_key(&stmt[idx].text)
            {
                let args = split_call_args(&stmt[idx + 2..close]);
                let arg_refs: Vec<IndexRefinement> = args
                    .iter()
                    .map(|a| eval_index_expr(a, state, defines, contracts))
                    .collect();
                let mut map = collector.borrow_mut();
                match map.get_mut(&stmt[idx].text) {
                    Some(existing) if existing.len() == arg_refs.len() => {
                        for (e, a) in existing.iter_mut().zip(arg_refs.iter()) {
                            *e = e.join(a);
                        }
                    }
                    None => {
                        map.insert(stmt[idx].text.clone(), arg_refs);
                    }
                    _ => {}
                }
            }
        }
    }

    // 2b. Apply `quant #bounds out_le #OUT, #LEN;` and `out_range #OUT, LO..HI;`
    //     contracts on direct calls.
    for idx in 0..stmt.len().saturating_sub(2) {
        if is_ident(&stmt[idx].text)
            && stmt[idx + 1].text == "("
            && let Some(close) = matching(stmt, idx + 1, "(", ")")
        {
            if let Some((out_idx, len_idx)) = contracts.out_le_param_of(&stmt[idx].text) {
                let args = split_call_args(&stmt[idx + 2..close]);
                if let (Some(out_arg), Some(len_arg)) = (args.get(out_idx), args.get(len_idx))
                    && out_arg.len() == 2
                    && out_arg[0].text == "&"
                    && is_ident(&out_arg[1].text)
                    && let Some(bound) = eval_bound_const(len_arg, state, defines, contracts)
                    && bound >= 0
                {
                    state
                        .vars
                        .insert(out_arg[1].text.clone(), IndexRefinement::range(0, bound));
                }
            }
            if let Some((out_idx, lo, hi)) = contracts.out_range_of(&stmt[idx].text) {
                let args = split_call_args(&stmt[idx + 2..close]);
                if let Some(out_arg) = args.get(out_idx)
                    && out_arg.len() == 2
                    && out_arg[0].text == "&"
                    && is_ident(&out_arg[1].text)
                {
                    state
                        .vars
                        .insert(out_arg[1].text.clone(), IndexRefinement::range(lo, hi));
                }
            }
        }
    }

    // 2c. Track NUL-termination of fixed-size byte arrays across `memset`/`strncpy`/`fgets`.
    update_nul_termination_from_stmt(stmt, state, defines, contracts);

    // 2d. Comma-separated scalar declarations (`int dno = 0, i = 1;`).
    if try_parse_multi_scalar_decl(stmt, state, defines, contracts) {
        return;
    }

    // 3. Scalar variable declaration `T x [= expr];` or assignment `x = expr;`.
    let eq_pos = stmt.iter().position(|t| t.text == "=");
    if let Some(eq) = eq_pos
        && stmt.get(eq + 1).is_none_or(|t| t.text != "=")
        && eq >= 1
    {
        let prev = stmt[eq - 1].text.as_str();
        // Compound assignment `x += k`, `x -= k`, etc.
        if matches!(prev, "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^")
            && eq >= 2
            && is_ident(&stmt[eq - 2].text)
        {
            let name = stmt[eq - 2].text.clone();
            let rhs = &stmt[eq + 1..];
            state.invalidate_paths_using(&name);
            if prev == "+"
                && let Some(k) = eval_const_expr(rhs, defines)
                && let Some(cur) = state.vars.get(&name).cloned()
            {
                state.vars.insert(name, cur.add_const(k));
            } else if prev == "-"
                && let Some(k) = eval_const_expr(rhs, defines)
                && let Some(cur) = state.vars.get(&name).cloned()
            {
                state.vars.insert(name, cur.add_const(-k));
            } else {
                state.reset_var(&name);
            }
            return;
        }
        if prev == "]" {
            // Subscript write `arr[idx] = rhs;` may mutate cached element paths.
            state.invalidate_all_mem_paths();
            return;
        }
        if is_ident(prev) {
            let lhs_slice = &stmt[..eq - 1];
            if lhs_slice.len() == 1 && lhs_slice[0].text == "*" {
                // Dereference write `*p = rhs;` mutates memory, not pointer `p`.
                state.invalidate_all_mem_paths();
                return;
            }
            let is_member_lhs = (lhs_slice.len() >= 2
                && lhs_slice[lhs_slice.len() - 2].text == "-"
                && lhs_slice[lhs_slice.len() - 1].text == ">")
                || lhs_slice.last().is_some_and(|t| t.text == ".");
            if !is_member_lhs {
                let type_tokens: Vec<&str> = lhs_slice.iter().map(|t| t.text.as_str()).collect();
                if let Some(base) = base_refinement_for_type(&type_tokens) {
                    state.base_types.insert(prev.to_owned(), base);
                } else if let Some(elem_base) = base_refinement_for_ptr_type(&type_tokens) {
                    state.ptr_elem_types.insert(prev.to_owned(), elem_base);
                } else if let Some(st) = extract_struct_type_name(&type_tokens) {
                    state.var_struct_types.insert(prev.to_owned(), st);
                }
                let rhs = &stmt[eq + 1..];
                state.invalidate_paths_using(prev);
                state.ptr_within.remove(prev);
                state.non_null_ptrs.remove(prev);
                state.ptr_alias.remove(prev);
                state.str_len_of.retain(|k, v| k != prev && v != prev);
                state
                    .validated_ptr_elem_hi
                    .retain(|ptr, (len_v, _)| ptr != prev && len_v != prev);
                if rhs.len() == 1 && is_ident(&rhs[0].text) {
                    state.ptr_alias.insert(prev.to_owned(), rhs[0].text.clone());
                } else {
                    let arms = unwrap_call_or_generic_arms(rhs);
                    if !arms.is_empty() {
                        let mut strlen_target: Option<String> = None;
                        let mut all_strlen = true;
                        let mut ptr_within_target: Option<String> = None;
                        let mut all_ptr_within = true;
                        for arm in &arms {
                            if let Some((callee, args)) = split_direct_call(arm) {
                                if let Some(str_idx) = contracts.ret_strlen_param_of(callee)
                                    && let Some(str_arg) = args.get(str_idx)
                                    && str_arg.len() == 1
                                    && is_ident(&str_arg[0].text)
                                {
                                    match &strlen_target {
                                        None => strlen_target = Some(str_arg[0].text.clone()),
                                        Some(t) if t == &str_arg[0].text => {}
                                        _ => all_strlen = false,
                                    }
                                } else {
                                    all_strlen = false;
                                }
                                if let Some(base_idx) = contracts.ret_ptr_within_param_of(callee)
                                    && let Some(base_arg) = args.get(base_idx)
                                    && base_arg.len() == 1
                                    && is_ident(&base_arg[0].text)
                                {
                                    match &ptr_within_target {
                                        None => ptr_within_target = Some(base_arg[0].text.clone()),
                                        Some(t) if t == &base_arg[0].text => {}
                                        _ => all_ptr_within = false,
                                    }
                                } else {
                                    all_ptr_within = false;
                                }
                            } else {
                                all_strlen = false;
                                all_ptr_within = false;
                                break;
                            }
                        }
                        if all_strlen && let Some(target) = strlen_target {
                            state.str_len_of.insert(target, prev.to_owned());
                        } else if all_ptr_within && let Some(target) = ptr_within_target {
                            state.ptr_within.insert(prev.to_owned(), target);
                        }
                    }
                }
                let mut val = eval_index_expr(rhs, state, defines, contracts);
                if let Some(base) = state.base_types.get(prev)
                    && base.lo == Some(0)
                    && val.lo.is_none()
                {
                    val = val.narrow_ge(0);
                }
                state.vars.insert(prev.to_owned(), val);
            } else if let Some(member_key) = extract_path_key(&stmt[..eq]) {
                let rhs = &stmt[eq + 1..];
                let mut val = eval_index_expr(rhs, state, defines, contracts);
                if val.lo.is_none()
                    && let Some(field_base) = field_base_refinement_for_path(&member_key, state)
                    && field_base.lo == Some(0)
                {
                    val = val.narrow_ge(0);
                }
                state.vars.insert(member_key, val);
            }
            return;
        }
    } else if eq_pos.is_none() {
        // Bare scalar declaration `size_t i;` or `int idx;`.
        if stmt.len() >= 2 && is_ident(&stmt[stmt.len() - 1].text) {
            let type_tokens: Vec<&str> = stmt[..stmt.len() - 1]
                .iter()
                .map(|t| t.text.as_str())
                .collect();
            if let Some(base) = base_refinement_for_type(&type_tokens) {
                let name = stmt[stmt.len() - 1].text.clone();
                state.base_types.insert(name.clone(), base.clone());
                state.vars.insert(name, base);
            } else if let Some(elem_base) = base_refinement_for_ptr_type(&type_tokens) {
                state
                    .ptr_elem_types
                    .insert(stmt[stmt.len() - 1].text.clone(), elem_base);
            } else if let Some(st) = extract_struct_type_name(&type_tokens) {
                state
                    .var_struct_types
                    .insert(stmt[stmt.len() - 1].text.clone(), st);
            }
        }
    }

    // 4. Standalone `x++` / `++x` / `x--` / `--x`: shift when provably overflow-free,
    //    otherwise widen conservatively.
    for i in 0..stmt.len().saturating_sub(2) {
        let inc_var =
            if stmt[i].text == "+" && stmt[i + 1].text == "+" && is_ident(&stmt[i + 2].text) {
                Some(&stmt[i + 2].text)
            } else if is_ident(&stmt[i].text) && stmt[i + 1].text == "+" && stmt[i + 2].text == "+"
            {
                Some(&stmt[i].text)
            } else {
                None
            };
        if let Some(var) = inc_var {
            state.invalidate_paths_using(var);
            if let Some(cur) = state.vars.get(var).cloned()
                && cur.hi.is_some_and(|h| h < i128::from(i32::MAX))
            {
                state.vars.insert(var.clone(), cur.add_const(1));
            } else if let Some(cur) = state.vars.get(var).cloned()
                && let Some(lo) = cur.lo
                && lo >= 0
            {
                state.vars.insert(
                    var.clone(),
                    IndexRefinement {
                        lo: Some(lo),
                        hi: None,
                        symbolic_lt: Vec::new(),
                    },
                );
            } else {
                state.reset_var(var);
            }
        }
        let dec_var =
            if stmt[i].text == "-" && stmt[i + 1].text == "-" && is_ident(&stmt[i + 2].text) {
                Some(&stmt[i + 2].text)
            } else if is_ident(&stmt[i].text) && stmt[i + 1].text == "-" && stmt[i + 2].text == "-"
            {
                Some(&stmt[i].text)
            } else {
                None
            };
        if let Some(var) = dec_var {
            state.invalidate_paths_using(var);
            if let Some(cur) = state.vars.get(var).cloned()
                && cur.lo.is_some_and(|l| l > i128::from(i32::MIN))
            {
                state.vars.insert(var.clone(), cur.add_const(-1));
            } else {
                state.reset_var(var);
            }
        }
    }
}

fn find_stmt_end(tokens: &[Token], start: usize) -> usize {
    if start >= tokens.len() {
        return tokens.len();
    }
    if tokens[start].text == "{"
        && let Some(close) = matching(tokens, start, "{", "}")
    {
        return close + 1;
    }
    // `if (...) stmt [else stmt]` is a single statement so `else if` chains stay intact.
    if tokens[start].text == "if"
        && tokens.get(start + 1).is_some_and(|t| t.text == "(")
        && let Some(close) = matching(tokens, start + 1, "(", ")")
    {
        let then_end = find_stmt_end(tokens, close + 1);
        if tokens.get(then_end).is_some_and(|t| t.text == "else") {
            return find_stmt_end(tokens, then_end + 1);
        }
        return then_end;
    }
    if tokens[start].text == "do" {
        let body_end = find_stmt_end(tokens, start + 1);
        if tokens.get(body_end).is_some_and(|t| t.text == "while")
            && tokens.get(body_end + 1).is_some_and(|t| t.text == "(")
            && let Some(close) = matching(tokens, body_end + 1, "(", ")")
        {
            return if tokens.get(close + 1).is_some_and(|t| t.text == ";") {
                close + 2
            } else {
                close + 1
            };
        }
        return body_end;
    }
    let mut i = start;
    while i < tokens.len() {
        if tokens[i].text == "("
            && let Some(close) = matching(tokens, i, "(", ")")
        {
            i = close + 1;
            continue;
        }
        if tokens[i].text == "{"
            && let Some(close) = matching(tokens, i, "{", "}")
        {
            return close + 1;
        }
        if tokens[i].text == ";" {
            return i + 1;
        }
        i += 1;
    }
    tokens.len()
}

fn walk_block(
    tokens: &[Token],
    unit_path: &str,
    function: &str,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    let mut i = 0usize;
    while i < tokens.len() {
        match tokens[i].text.as_str() {
            "if" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let cond = &tokens[i + 2..close_paren];
                    check_subscripts_in_expr(
                        cond, unit_path, function, state, defines, contracts, report,
                    );
                    let then_start = close_paren + 1;
                    let then_end = find_stmt_end(tokens, then_start);
                    let then_slice = &tokens[then_start..then_end];

                    let mut then_state = state.clone();
                    update_nul_termination_from_stmt(cond, &mut then_state, defines, contracts);
                    narrow_state_by_condition(cond, true, &mut then_state, defines, contracts);
                    walk_stmt_or_block(
                        then_slice,
                        unit_path,
                        function,
                        &mut then_state,
                        defines,
                        contracts,
                        report,
                    );

                    if tokens.get(then_end).is_some_and(|t| t.text == "else") {
                        let else_start = then_end + 1;
                        let else_end = find_stmt_end(tokens, else_start);
                        let else_slice = &tokens[else_start..else_end];
                        let mut else_state = state.clone();
                        narrow_state_by_condition(cond, false, &mut else_state, defines, contracts);
                        walk_stmt_or_block(
                            else_slice,
                            unit_path,
                            function,
                            &mut else_state,
                            defines,
                            contracts,
                            report,
                        );
                        let then_exits = block_always_exits_function(then_slice);
                        let else_exits = block_always_exits_function(else_slice);
                        if then_exits && !else_exits {
                            *state = else_state;
                        } else if else_exits && !then_exits {
                            *state = then_state;
                        } else {
                            then_state.join_with(&else_state);
                            *state = then_state;
                        }
                        i = else_end;
                        continue;
                    }
                    if block_always_exits_function(then_slice)
                        || block_is_pure_loop_exit(then_slice)
                    {
                        narrow_state_by_condition(cond, false, state, defines, contracts);
                    } else {
                        // Implicit `else` path satisfies `!cond`: narrow before joining
                        // so clamp-in-place idioms (`if (len > MAX) len = MAX;`) retain
                        // `hi <= MAX`.
                        let mut else_state = state.clone();
                        narrow_state_by_condition(cond, false, &mut else_state, defines, contracts);
                        else_state.join_with(&then_state);
                        *state = else_state;
                    }
                    i = then_end;
                    continue;
                }
            }
            "for" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let header = &tokens[i + 2..close_paren];
                    let body_start = close_paren + 1;
                    let body_end = find_stmt_end(tokens, body_start);
                    let body_slice = &tokens[body_start..body_end];

                    // Split `for (init; cond; step)` on top-level `;`.
                    let semis: Vec<usize> = header
                        .iter()
                        .enumerate()
                        .filter_map(|(idx, t)| (t.text == ";").then_some(idx))
                        .collect();
                    let mut loop_state = state.clone();
                    let mut post_for_var: Option<(String, IndexRefinement)> = None;
                    let mut bounded_for_iters: Option<(String, i128)> = None;
                    let mut pass1_prefix_var: Option<String> = None;
                    let mut pass2_consumed_ptr: Option<String> = None;
                    if semis.len() >= 2 {
                        let init = &header[..semis[0]];
                        let cond = &header[semis[0] + 1..semis[1]];
                        let step = &header[semis[1] + 1..];
                        analyze_simple_stmt(
                            init,
                            unit_path,
                            function,
                            &mut loop_state,
                            defines,
                            contracts,
                            report,
                        );
                        let step_unit_inc_var = if step.len() == 3 {
                            if is_ident(&step[0].text) && step[1].text == "+" && step[2].text == "+"
                            {
                                Some(step[0].text.clone())
                            } else if step[0].text == "+"
                                && step[1].text == "+"
                                && is_ident(&step[2].text)
                            {
                                Some(step[2].text.clone())
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        if let Some(ref iv) = step_unit_inc_var
                            && init_sets_var_to_zero(init, iv)
                        {
                            pass1_prefix_var = Some(iv.clone());
                        }
                        // Two-pass validated-prefix decode loop:
                        // `for (...; len_var > 0; len_var--, ptr++)` where `ptr` was validated
                        // over `[0, len_var)` to satisfy `0 <= ptr[k] <= max_hi`.
                        if let Some((ptr_name, max_hi)) = match_pass2_validated_ptr_loop(
                            cond,
                            step,
                            body_slice,
                            &state.validated_ptr_elem_hi,
                        ) {
                            if let Some(elem_ref) = loop_state.ptr_elem_types.get_mut(&ptr_name) {
                                *elem_ref = elem_ref.narrow_le(max_hi);
                            }
                            pass2_consumed_ptr = Some(ptr_name);
                        }
                        let mut loop_var_and_lo: Option<(String, i128)> = None;
                        if let Some(eq) = init.iter().position(|t| t.text == "=")
                            && eq >= 1
                            && is_ident(&init[eq - 1].text)
                        {
                            let var = &init[eq - 1].text;
                            let is_inc = step.iter().any(|t| t.text == "+");
                            let is_dec = step.iter().any(|t| t.text == "-");
                            let is_unit_inc = step_unit_inc_var.as_deref() == Some(var.as_str());
                            if is_inc
                                && let Some(init_ref) = loop_state.vars.get(var).cloned()
                                && let Some(lo) = init_ref.lo
                            {
                                if is_unit_inc {
                                    loop_var_and_lo = Some((var.clone(), lo));
                                }
                                loop_state.vars.insert(
                                    var.clone(),
                                    IndexRefinement {
                                        lo: Some(lo),
                                        hi: None,
                                        symbolic_lt: Vec::new(),
                                    },
                                );
                            } else if is_dec
                                && let Some(init_ref) = loop_state.vars.get(var).cloned()
                                && let Some(hi) = init_ref.hi
                            {
                                loop_state.vars.insert(
                                    var.clone(),
                                    IndexRefinement {
                                        lo: None,
                                        hi: Some(hi),
                                        symbolic_lt: Vec::new(),
                                    },
                                );
                            } else {
                                loop_state.reset_var(var);
                            }
                        } else if init.is_empty()
                            && let Some(var) = step_unit_inc_var
                            && let Some(init_ref) = loop_state.vars.get(&var).cloned()
                            && let Some(lo) = init_ref.lo
                        {
                            loop_var_and_lo = Some((var.clone(), lo));
                            loop_state.vars.insert(
                                var,
                                IndexRefinement {
                                    lo: Some(lo),
                                    hi: None,
                                    symbolic_lt: Vec::new(),
                                },
                            );
                        }
                        loop_state.invalidate_all_mem_paths();
                        narrow_state_by_condition(cond, true, &mut loop_state, defines, contracts);
                        if let Some((var, lo)) = loop_var_and_lo
                            && !block_mutates_var(body_slice, &var)
                            && let Some(in_loop) = loop_state.vars.get(&var)
                            && let Some(in_hi) = in_loop.hi
                            && let Some(exit_hi) = in_hi.checked_add(1)
                            && exit_hi >= lo
                        {
                            if let Some(max_iters) = exit_hi.checked_sub(lo) {
                                bounded_for_iters = Some((var.clone(), max_iters));
                            }
                            post_for_var = Some((var, IndexRefinement::range(lo, exit_hi)));
                        }
                    }
                    // Pre-loop snapshot of non-induction variables with recursive mutations.
                    let mut post_loop_mutated: Vec<(String, IndexRefinement)> = Vec::new();
                    let tracked_vars: Vec<String> = state.vars.keys().cloned().collect();
                    for v in tracked_vars {
                        if bounded_for_iters.as_ref().is_some_and(|(iv, _)| iv == &v) {
                            continue;
                        }
                        if !block_has_recursive_mutation(body_slice, &v) {
                            continue;
                        }
                        if let Some(inc_count) = count_unit_increments_only(body_slice, &v)
                            && inc_count > 0
                        {
                            if let Some((_, max_iters)) = &bounded_for_iters
                                && let Some(pre) = state.vars.get(&v)
                                && let Some(pre_lo) = pre.lo
                                && let Some(pre_hi) = pre.hi
                                && let Some(delta) = max_iters.checked_mul(inc_count as i128)
                                && let Some(post_hi) = pre_hi.checked_add(delta)
                            {
                                // Inside the loop, `v` can reach `pre_hi + (max_iters - 1) * inc_count`;
                                // after the loop, `v` is in `[pre_lo, pre_hi + max_iters * inc_count]`.
                                let in_hi = post_hi.saturating_sub(inc_count as i128).max(pre_lo);
                                loop_state
                                    .vars
                                    .insert(v.clone(), IndexRefinement::range(pre_lo, in_hi));
                                post_loop_mutated
                                    .push((v, IndexRefinement::range(pre_lo, post_hi)));
                            } else if let Some(pre) = state.vars.get(&v)
                                && let Some(pre_lo) = pre.lo
                            {
                                // Unbounded monotone increment: preserves lower bound `pre_lo`.
                                let mono = IndexRefinement {
                                    lo: Some(pre_lo),
                                    hi: None,
                                    symbolic_lt: Vec::new(),
                                };
                                loop_state.vars.insert(v.clone(), mono.clone());
                                post_loop_mutated.push((v, mono));
                            } else {
                                let base = state
                                    .base_types
                                    .get(&v)
                                    .cloned()
                                    .unwrap_or_else(IndexRefinement::top);
                                loop_state.vars.insert(v.clone(), base.clone());
                                post_loop_mutated.push((v, base));
                            }
                        } else {
                            let base = state
                                .base_types
                                .get(&v)
                                .cloned()
                                .unwrap_or_else(IndexRefinement::top);
                            loop_state.vars.insert(v.clone(), base.clone());
                            post_loop_mutated.push((v, base));
                        }
                    }
                    walk_stmt_or_block(
                        body_slice,
                        unit_path,
                        function,
                        &mut loop_state,
                        defines,
                        contracts,
                        report,
                    );
                    state.join_with(&loop_state);
                    for (v, post_ref) in post_loop_mutated {
                        state.vars.insert(v, post_ref);
                    }
                    if let Some((var, exit_ref)) = post_for_var {
                        state.vars.insert(var, exit_ref);
                    }
                    if let Some(ptr_name) = pass2_consumed_ptr {
                        state.validated_ptr_elem_hi.remove(&ptr_name);
                    }
                    if let Some(iv) = pass1_prefix_var {
                        for (ptr_name, max_hi) in detect_validated_ptr_prefixes(
                            body_slice,
                            &iv,
                            &state.ptr_elem_types,
                            defines,
                            &state.line_char_literals,
                        ) {
                            state
                                .validated_ptr_elem_hi
                                .insert(ptr_name, (iv.clone(), max_hi));
                        }
                    }
                    i = body_end;
                    continue;
                }
            }
            "while" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let cond = &tokens[i + 2..close_paren];
                    let body_start = close_paren + 1;
                    let body_end = find_stmt_end(tokens, body_start);
                    let body_slice = &tokens[body_start..body_end];
                    let mut loop_state = state.clone();
                    loop_state.invalidate_all_mem_paths();
                    update_nul_termination_from_stmt(cond, &mut loop_state, defines, contracts);
                    narrow_state_by_condition(cond, true, &mut loop_state, defines, contracts);
                    walk_stmt_or_block(
                        body_slice,
                        unit_path,
                        function,
                        &mut loop_state,
                        defines,
                        contracts,
                        report,
                    );
                    state.join_with(&loop_state);
                    if !block_has_top_level_break(body_slice) {
                        narrow_state_by_condition(cond, false, state, defines, contracts);
                    }
                    i = body_end;
                    continue;
                }
            }
            "do" => {
                let body_start = i + 1;
                let body_end = find_stmt_end(tokens, body_start);
                let body_slice = &tokens[body_start..body_end];
                let mut loop_state = state.clone();
                loop_state.invalidate_all_mem_paths();
                let do_cond = if tokens.get(body_end).is_some_and(|t| t.text == "while")
                    && tokens.get(body_end + 1).is_some_and(|t| t.text == "(")
                    && let Some(close_paren) = matching(tokens, body_end + 1, "(", ")")
                {
                    Some((&tokens[body_end + 2..close_paren], close_paren))
                } else {
                    None
                };
                // Sound entry/back-edge invariant for `do { ... v++ ... } while (cond)`:
                // on iteration 1 `v` has `pre_lo`, and on every back-edge `cond` held
                // before re-entry so `v <= cond_hi`. If `v` is only incremented in the
                // body (never decremented or arbitrarily assigned), then on entry to
                // every iteration `v` is in `[pre_lo, max(pre_hi, cond_hi)]`.
                if let Some((cond, _)) = do_cond {
                    let mut cond_state = state.clone();
                    narrow_state_by_condition(cond, true, &mut cond_state, defines, contracts);
                    let tracked_vars: Vec<String> = state.vars.keys().cloned().collect();
                    for v in tracked_vars {
                        if !block_mutates_var(body_slice, &v) {
                            continue;
                        }
                        if count_unit_increments_only(body_slice, &v).is_some_and(|c| c > 0)
                            && let Some(pre) = state.vars.get(&v)
                            && let Some(pre_lo) = pre.lo
                            && let Some(pre_hi) = pre.hi
                            && let Some(cond_hi) = cond_state.vars.get(&v).and_then(|r| r.hi)
                        {
                            loop_state
                                .vars
                                .insert(v, IndexRefinement::range(pre_lo, pre_hi.max(cond_hi)));
                        } else {
                            loop_state.reset_var(&v);
                        }
                    }
                }
                walk_stmt_or_block(
                    body_slice,
                    unit_path,
                    function,
                    &mut loop_state,
                    defines,
                    contracts,
                    report,
                );
                state.join_with(&loop_state);
                if let Some((cond, close_paren)) = do_cond {
                    check_subscripts_in_expr(
                        cond, unit_path, function, state, defines, contracts, report,
                    );
                    i = if tokens.get(close_paren + 1).is_some_and(|t| t.text == ";") {
                        close_paren + 2
                    } else {
                        close_paren + 1
                    };
                } else {
                    i = body_end;
                }
                continue;
            }
            "switch" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let expr = &tokens[i + 2..close_paren];
                    check_subscripts_in_expr(
                        expr, unit_path, function, state, defines, contracts, report,
                    );
                    let body_start = close_paren + 1;
                    let body_end = find_stmt_end(tokens, body_start);
                    let body_slice = &tokens[body_start..body_end];
                    let mut switch_state = state.clone();
                    walk_stmt_or_block(
                        body_slice,
                        unit_path,
                        function,
                        &mut switch_state,
                        defines,
                        contracts,
                        report,
                    );
                    state.join_with(&switch_state);
                    i = body_end;
                    continue;
                }
            }
            "case" => {
                // Skip `case EXPR:` label so the following statements are walked normally.
                if let Some(colon) = tokens[i + 1..].iter().position(|t| t.text == ":") {
                    i += colon + 2;
                    continue;
                }
            }
            "default" if tokens.get(i + 1).is_some_and(|t| t.text == ":") => {
                i += 2;
                continue;
            }
            _ if is_ident(&tokens[i].text) && tokens.get(i + 1).is_some_and(|t| t.text == ":") => {
                i += 2;
                continue;
            }
            "{" => {
                if let Some(close) = matching(tokens, i, "{", "}") {
                    let mut inner = state.clone();
                    walk_block(
                        &tokens[i + 1..close],
                        unit_path,
                        function,
                        &mut inner,
                        defines,
                        contracts,
                        report,
                    );
                    state.join_with(&inner);
                    i = close + 1;
                    continue;
                }
            }
            // Macro loop/control header followed by a block: `mk_list_foreach(head, &list) { ... }`.
            _ if is_ident(&tokens[i].text)
                && tokens.get(i + 1).is_some_and(|t| t.text == "(")
                && let Some(close_paren) = matching(tokens, i + 1, "(", ")")
                && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
                && let Some(close_brace) = matching(tokens, close_paren + 1, "{", "}") =>
            {
                let header_args = &tokens[i + 2..close_paren];
                check_subscripts_in_expr(
                    header_args,
                    unit_path,
                    function,
                    state,
                    defines,
                    contracts,
                    report,
                );
                let body = &tokens[close_paren + 2..close_brace];
                let mut loop_state = state.clone();
                loop_state.invalidate_all_mem_paths();
                let tracked_vars: Vec<String> = state.vars.keys().cloned().collect();
                for v in tracked_vars {
                    if block_has_recursive_mutation(body, &v) {
                        loop_state.reset_var(&v);
                    }
                }
                walk_block(
                    body,
                    unit_path,
                    function,
                    &mut loop_state,
                    defines,
                    contracts,
                    report,
                );
                state.join_with(&loop_state);
                i = close_brace + 1;
                continue;
            }
            _ => {}
        }

        let end = find_stmt_end(tokens, i);
        let stmt = if end > i && tokens[end - 1].text == ";" {
            &tokens[i..end - 1]
        } else {
            &tokens[i..end]
        };
        analyze_simple_stmt(stmt, unit_path, function, state, defines, contracts, report);
        i = end.max(i + 1);
    }
}

fn walk_stmt_or_block(
    tokens: &[Token],
    unit_path: &str,
    function: &str,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    if tokens.len() >= 2
        && tokens[0].text == "{"
        && matching(tokens, 0, "{", "}") == Some(tokens.len() - 1)
    {
        walk_block(
            &tokens[1..tokens.len() - 1],
            unit_path,
            function,
            state,
            defines,
            contracts,
            report,
        );
    } else {
        walk_block(
            tokens, unit_path, function, state, defines, contracts, report,
        );
    }
}

fn seed_param_types(param_tokens: &[Token], state: &mut FlowState) {
    let mut start = 0usize;
    let mut depth = 0usize;
    for i in 0..=param_tokens.len() {
        let is_sep = i == param_tokens.len() || (depth == 0 && param_tokens[i].text == ",");
        if i < param_tokens.len() {
            if param_tokens[i].text == "(" {
                depth += 1;
            } else if param_tokens[i].text == ")" {
                depth = depth.saturating_sub(1);
            }
        }
        if is_sep {
            let slice = &param_tokens[start..i];
            if slice.len() >= 2 && is_ident(&slice[slice.len() - 1].text) {
                let name = slice[slice.len() - 1].text.clone();
                let type_tokens: Vec<&str> = slice[..slice.len() - 1]
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect();
                if let Some(base) = base_refinement_for_type(&type_tokens) {
                    state.base_types.insert(name.clone(), base.clone());
                    state.vars.insert(name, base);
                } else if let Some(elem_base) = base_refinement_for_ptr_type(&type_tokens) {
                    state.ptr_elem_types.insert(name, elem_base);
                } else if let Some(st) = extract_struct_type_name(&type_tokens) {
                    state.var_struct_types.insert(name, st);
                }
            } else if slice.len() >= 4
                && slice[slice.len() - 1].text == "]"
                && let Some(lbrack) = slice.iter().position(|t| t.text == "[")
                && lbrack >= 2
                && is_ident(&slice[lbrack - 1].text)
            {
                // Array-syntax parameter (`const unsigned char src[]` or `uint8_t buf[16]`).
                let name = slice[lbrack - 1].text.clone();
                let type_tokens: Vec<&str> = slice[..lbrack - 1]
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect();
                if let Some(elem_base) = base_refinement_for_type(&type_tokens) {
                    state.ptr_elem_types.insert(name, elem_base);
                }
            }
            start = i + 1;
        }
    }
}

/// Collect constant return-value ranges `[min, max]` for intra-unit `static`
/// helper functions whose every `return` statement returns a compile-time
/// constant integer and whose body cannot fall off the end without returning.
fn collect_static_const_return_ranges(
    tokens: &[Token],
    defines: &BTreeMap<String, i128>,
) -> BTreeMap<String, (i128, i128)> {
    let mut out = BTreeMap::new();
    let mut idx = 0usize;
    while idx < tokens.len() {
        if is_ident(&tokens[idx].text)
            && tokens.get(idx + 1).is_some_and(|t| t.text == "(")
            && let Some(close_paren) = matching(tokens, idx + 1, "(", ")")
            && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
            && let Some(close_brace) = matching(tokens, close_paren + 1, "{", "}")
        {
            // Check whether `static` appears in the declaration header preceding `idx`.
            let header_start = tokens[..idx]
                .iter()
                .rposition(|t| matches!(t.text.as_str(), ";" | "}"))
                .map_or(0, |p| p + 1);
            let is_static = tokens[header_start..idx].iter().any(|t| t.text == "static");
            let body = &tokens[close_paren + 2..close_brace];
            if is_static && let Some(range) = const_return_range_of_body(body, defines) {
                out.insert(tokens[idx].text.clone(), range);
            }
            idx = close_brace + 1;
            continue;
        }
        if tokens[idx].text == "{"
            && let Some(close) = matching(tokens, idx, "{", "}")
        {
            idx = close + 1;
            continue;
        }
        idx += 1;
    }
    out
}

fn const_return_range_of_body(
    body: &[Token],
    defines: &BTreeMap<String, i128>,
) -> Option<(i128, i128)> {
    // Require that control cannot fall off the end: either the last top-level
    // statement is `return ...;` or a `switch (...) { ... default: ... }` with
    // no `break` at switch level.
    let mut last_stmt_start = None;
    let mut i = 0usize;
    while i < body.len() {
        last_stmt_start = Some(i);
        i = find_stmt_end(body, i).max(i + 1);
    }
    let last_start = last_stmt_start?;
    let last_stmt = &body[last_start..];
    let exhaustive = if last_stmt.first().is_some_and(|t| t.text == "return") {
        true
    } else if last_stmt.first().is_some_and(|t| t.text == "switch")
        && last_stmt.get(1).is_some_and(|t| t.text == "(")
        && let Some(close_p) = matching(last_stmt, 1, "(", ")")
        && last_stmt.get(close_p + 1).is_some_and(|t| t.text == "{")
        && let Some(close_b) = matching(last_stmt, close_p + 1, "{", "}")
    {
        let sw_body = &last_stmt[close_p + 2..close_b];
        let has_default = sw_body
            .windows(2)
            .any(|w| w[0].text == "default" && w[1].text == ":");
        has_default && !block_has_top_level_break(sw_body)
    } else {
        false
    };
    if !exhaustive {
        return None;
    }
    let mut min_v: Option<i128> = None;
    let mut max_v: Option<i128> = None;
    let mut j = 0usize;
    while j < body.len() {
        if body[j].text == "return" {
            let end = find_stmt_end(body, j);
            let expr = if end > j + 1 && body[end - 1].text == ";" {
                &body[j + 1..end - 1]
            } else {
                &body[j + 1..end]
            };
            let v = eval_const_expr(expr, defines)?;
            min_v = Some(min_v.map_or(v, |m| m.min(v)));
            max_v = Some(max_v.map_or(v, |m| m.max(v)));
            j = end.max(j + 1);
            continue;
        }
        j += 1;
    }
    min_v.zip(max_v)
}

/// True when `func_name` is referenced in `tokens` outside a direct call
/// `func_name(...)` or its own definition header (e.g. taken as a function pointer).
fn is_function_address_taken(tokens: &[Token], func_name: &str) -> bool {
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.text != func_name {
            continue;
        }
        if tokens.get(idx + 1).is_some_and(|t| t.text == "(") {
            continue;
        }
        return true;
    }
    false
}

/// Analyze one or more C translation units `(unit_path, source)` for fixed-size
/// array boundary conditions under `c.array.refinement.v1`.
#[must_use]
pub fn analyze_c_units_array_bounds(units: &[(String, String)]) -> ArrayBoundsReport {
    analyze_c_units_array_bounds_with_contracts(units, &ArrayBoundsContractTable::default())
}

/// Analyze one or more C translation units using explicit `quant #bounds`
/// contracts (from `#import std.contract.bounds;` / `--contracts`).
#[must_use]
pub fn analyze_c_units_array_bounds_with_contracts(
    units: &[(String, String)],
    contracts: &ArrayBoundsContractTable,
) -> ArrayBoundsReport {
    let mut report = ArrayBoundsReport {
        verdict: RefinementVerdict::Safe,
        checked_functions: 0,
        checked_arrays: 0,
        checked_accesses: 0,
        safe_accesses: 0,
        unknown_accesses: 0,
        unsafe_accesses: 0,
        function_verdicts: BTreeMap::new(),
        diagnostics: Vec::new(),
    };

    for (unit_path, source) in units {
        let active_source = strip_disabled_if0_blocks(source);
        let define_events = extract_integer_define_events(&active_source);
        let unit_defines = defines_at_line(&define_events, usize::MAX);
        let (tokens, _) = tokenize_with_conditionals(&active_source);
        let static_ret_ranges = Rc::new(collect_static_const_return_ranges(&tokens, &unit_defines));
        let static_helpers = Rc::new(collect_static_helpers(&tokens));
        let struct_field_types = Rc::new(collect_struct_field_types(&tokens));

        // Collect top-level functions and file-scope fixed-size arrays once.
        struct UnitFunction<'a> {
            name: String,
            params: &'a [Token],
            body: &'a [Token],
            visible_arrays: BTreeMap<String, ArrayDecl>,
            defines: BTreeMap<String, i128>,
        }
        let mut file_arrays: BTreeMap<String, ArrayDecl> = BTreeMap::new();
        let mut unit_funcs: Vec<UnitFunction<'_>> = Vec::new();
        let mut idx = 0usize;
        while idx < tokens.len() {
            if is_ident(&tokens[idx].text)
                && tokens.get(idx + 1).is_some_and(|t| t.text == "(")
                && let Some(close_paren) = matching(&tokens, idx + 1, "(", ")")
                && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
                && let Some(close_brace) = matching(&tokens, close_paren + 1, "{", "}")
            {
                let start_line = tokens[idx].line;
                let end_line = tokens[close_brace].line;
                unit_funcs.push(UnitFunction {
                    name: tokens[idx].text.clone(),
                    params: &tokens[idx + 2..close_paren],
                    body: &tokens[close_paren + 2..close_brace],
                    visible_arrays: file_arrays.clone(),
                    defines: defines_for_function(&define_events, start_line, end_line),
                });
                idx = close_brace + 1;
                continue;
            }
            if tokens[idx].text == "{"
                && let Some(close) = matching(&tokens, idx, "{", "}")
            {
                idx = close + 1;
                continue;
            }
            if tokens[idx].text == ";" {
                idx += 1;
                continue;
            }
            let stmt_end = find_stmt_end(&tokens, idx);
            if stmt_end > idx
                && (tokens[stmt_end - 1].text == ";"
                    || (tokens[stmt_end - 1].text == "}"
                        && tokens.get(stmt_end).is_some_and(|t| t.text == ";")))
            {
                let (stmt, next_idx) = if tokens[stmt_end - 1].text == ";" {
                    (&tokens[idx..stmt_end - 1], stmt_end)
                } else {
                    (&tokens[idx..stmt_end], stmt_end + 1)
                };
                let stmt_defines = defines_at_line(&define_events, tokens[idx].line);
                if let Some((name, decl, _)) = try_parse_array_decl(stmt, &stmt_defines) {
                    file_arrays.insert(name, decl);
                    report.checked_arrays += 1;
                }
                idx = next_idx;
                continue;
            }
            idx += 1;
        }

        // Pass 1: collect joined argument refinements for direct calls to
        // non-address-taken intra-unit `static` functions.
        let call_args_collector = Rc::new(std::cell::RefCell::new(BTreeMap::new()));
        if !static_helpers.is_empty() {
            let mut scratch_report = ArrayBoundsReport {
                verdict: RefinementVerdict::Safe,
                checked_functions: 0,
                checked_arrays: 0,
                checked_accesses: 0,
                safe_accesses: 0,
                unknown_accesses: 0,
                unsafe_accesses: 0,
                function_verdicts: BTreeMap::new(),
                diagnostics: Vec::new(),
            };
            let line_char_literals = Rc::new(extract_char_literals_by_line(source));
            for func in &unit_funcs {
                let mut state = FlowState {
                    arrays: func.visible_arrays.clone(),
                    static_ret_ranges: Rc::clone(&static_ret_ranges),
                    static_helpers: Rc::clone(&static_helpers),
                    struct_field_types: Rc::clone(&struct_field_types),
                    static_call_args: Some(Rc::clone(&call_args_collector)),
                    line_char_literals: Rc::clone(&line_char_literals),
                    ..Default::default()
                };
                seed_param_types(func.params, &mut state);
                walk_block(
                    func.body,
                    unit_path,
                    &func.name,
                    &mut state,
                    &func.defines,
                    contracts,
                    &mut scratch_report,
                );
            }
        }
        let collected_call_args = call_args_collector.borrow();

        // Pass 2: real bounds check, seeding non-address-taken `static` helpers
        // with the sound join of all in-unit call-site argument refinements.
        let line_char_literals = Rc::new(extract_char_literals_by_line(source));
        for func in &unit_funcs {
            let mut state = FlowState {
                arrays: func.visible_arrays.clone(),
                static_ret_ranges: Rc::clone(&static_ret_ranges),
                static_helpers: Rc::clone(&static_helpers),
                struct_field_types: Rc::clone(&struct_field_types),
                line_char_literals: Rc::clone(&line_char_literals),
                ..Default::default()
            };
            seed_param_types(func.params, &mut state);
            if let Some((param_names, _)) = static_helpers.get(&func.name)
                && !is_function_address_taken(&tokens, &func.name)
                && let Some(arg_refs) = collected_call_args.get(&func.name)
                && arg_refs.len() == param_names.len()
            {
                for (pname, aref) in param_names.iter().zip(arg_refs.iter()) {
                    if let Some(cur) = state.vars.get_mut(pname) {
                        if let Some(lo) = aref.lo {
                            *cur = cur.narrow_ge(lo);
                        }
                        if let Some(hi) = aref.hi {
                            *cur = cur.narrow_le(hi);
                        }
                    }
                }
            }
            report.checked_functions += 1;
            report
                .function_verdicts
                .entry(func.name.clone())
                .or_insert(RefinementVerdict::Safe);
            walk_block(
                func.body,
                unit_path,
                &func.name,
                &mut state,
                &func.defines,
                contracts,
                &mut report,
            );
        }
    }

    report.diagnostics.sort();
    report.diagnostics.dedup();
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proves_const_loop_guard_sizeof_and_bitmask_safe() {
        let src = r#"
#define BUF_LEN 64
void ok_patterns(int idx, unsigned int u, uint8_t byte) {
    char buf[BUF_LEN];
    int table[256];
    int i;

    buf[0] = 'a';
    buf[sizeof(buf) - 1] = '\0';
    table[byte] = 1;
    buf[u & 63] = 'b';
    buf[u % 64] = 'c';

    for (i = 0; i < BUF_LEN; i++) {
        buf[i] = 0;
    }
    if (idx >= 0 && idx < BUF_LEN) {
        buf[idx] = 'd';
    }
    if (idx < 0 || idx >= BUF_LEN) {
        return;
    }
    buf[idx] = 'e';
}
"#;
        let report = analyze_c_units_array_bounds(&[("ok.c".into(), src.into())]);
        assert_eq!(
            report.verdict,
            RefinementVerdict::Safe,
            "all guarded accesses must be Safe: {:?}",
            report.diagnostics
        );
        assert_eq!(report.safe_accesses, 8);
        assert_eq!(report.unsafe_accesses, 0);
        assert_eq!(report.unknown_accesses, 0);
    }

    #[test]
    fn detects_off_by_one_and_negative_index_unsafe() {
        let src = r#"
void bad_patterns(void) {
    char buf[16];
    buf[16] = '\0';
    buf[sizeof(buf)] = '\0';
    buf[-1] = 'x';
}
"#;
        let report = analyze_c_units_array_bounds(&[("bad.c".into(), src.into())]);
        assert_eq!(report.verdict, RefinementVerdict::Unsafe);
        assert_eq!(report.unsafe_accesses, 3);
        assert_eq!(report.safe_accesses, 0);
    }

    #[test]
    fn keeps_unguarded_snprintf_and_unbounded_index_unknown_fail_closed() {
        let src = r#"
void unguarded(int idx) {
    char buf[32];
    int n = snprintf(buf, sizeof(buf), "hi");
    buf[n] = '\0';
    buf[idx] = 'x';
}
"#;
        let report = analyze_c_units_array_bounds(&[("unknown.c".into(), src.into())]);
        assert_eq!(report.verdict, RefinementVerdict::Unknown);
        assert_eq!(report.unknown_accesses, 2);
        assert_eq!(report.unsafe_accesses, 0);
    }

    #[test]
    fn quant_bounds_contract_refines_strnlen_while_keeping_snprintf_unknown() {
        let qv = r#"
module contract;
#import std.contract.bounds;

extern fn strnlen(s: ptr<const, u8>, maxlen: usize) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_le #maxlen;
};

extern fn fread(ptr: ptr<mut, u8>, size: usize, nmemb: usize, stream: ptr<mut, u8>) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_le #nmemb;
};

extern fn strftime(s: ptr<mut, u8>, max: usize, fmt: ptr<const, u8>, tm: ptr<const, u8>) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_lt #max;
};

extern fn read(fd: i32, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_signed_le #count;
};

extern fn encode_out(dst: ptr<mut, u8>, dlen: usize, olen: ptr<mut, usize>, src: ptr<const, u8>, slen: usize) -> i32
contract {
    requires array_bounds_contract_v1;
    quant #bounds out_le #olen, #dlen;
};
"#;
        let contracts =
            qcore_contract::array_bounds_contract::load_array_bounds_contracts(&BTreeMap::from([
                ("test_bounds.qv".into(), qv.into()),
            ]))
            .unwrap();
        let src = r#"
void bounded_call(const char *src) {
    char buf[32];
    size_t n = strnlen(src, sizeof(buf) - 1);
    buf[n] = '\0';
}
"#;
        let ok = analyze_c_units_array_bounds_with_contracts(
            &[("strnlen.c".into(), src.into())],
            &contracts,
        );
        assert_eq!(
            ok.verdict,
            RefinementVerdict::Safe,
            "strnlen(src, sizeof(buf) - 1) must be proved Safe via quant #bounds: {:?}",
            ok.diagnostics
        );

        let posix_and_out = r#"
void posix_patterns(int fd, void *f, const void *tm, const unsigned char *h) {
    char buf[64];
    char out[256];
    size_t olen = 0;
    size_t n = fread(buf, 1, sizeof(buf) - 1, f);
    buf[n] = '\0';
    size_t t = strftime(buf, sizeof(buf), "%Y", tm);
    buf[t] = '\0';
    ssize_t r = read(fd, buf, sizeof(buf) - 1);
    if (r <= 0) {
        return;
    }
    buf[r] = '\0';
    encode_out(out, sizeof(out) - 1, &olen, h, 32);
    out[olen] = '\0';
}
"#;
        let ok2 = analyze_c_units_array_bounds_with_contracts(
            &[("posix.c".into(), posix_and_out.into())],
            &contracts,
        );
        assert_eq!(
            ok2.verdict,
            RefinementVerdict::Safe,
            "fread/strftime/guarded-read/out_le must be proved Safe: {:?}",
            ok2.diagnostics
        );

        // Unguarded `read` can return -1 -> must stay Unknown (fail-closed)!
        let unguarded_read = r#"
void bad_read(int fd) {
    char buf[64];
    ssize_t r = read(fd, buf, sizeof(buf) - 1);
    buf[r] = '\0';
}
"#;
        let unk = analyze_c_units_array_bounds_with_contracts(
            &[("unguarded_read.c".into(), unguarded_read.into())],
            &contracts,
        );
        assert_eq!(unk.verdict, RefinementVerdict::Unknown);
    }

    #[test]
    fn proves_clamp_switch_ternary_mul_cast_break_and_post_for_safe() {
        let src = r#"
void refined_idioms(size_t len, uint32_t value, int kind, const char *s, size_t n) {
    char buf[32];
    char hex_out[64];
    int tbl[256];
    int pair[2];

    /* 1. Clamp-in-place inside switch/case */
    switch (kind) {
    case 1:
        if (len > sizeof(buf) - 1) {
            len = sizeof(buf) - 1;
        }
        buf[len] = '\0';
        break;
    default:
        break;
    }

    /* 2. Positive-constant scaling `i * 2` and `i * 2 + 1` */
    for (size_t i = 0; i < 32; i++) {
        hex_out[i * 2] = '0';
        hex_out[i * 2 + 1] = '1';
    }

    /* 3. Ternary branch join */
    pair[kind < 0 ? 0 : 1] = 1;

    /* 4. Unsigned byte cast `(unsigned char)` -> [0, 255] */
    int v = tbl[(unsigned char) s[0]];
    (void) v;

    /* 5. Pure loop-exit `break` guard */
    while (n > 0) {
        int m = kind;
        if (m <= 0 || m >= sizeof(buf)) {
            break;
        }
        buf[m] = '\0';
        n--;
    }

    /* 6. Post-`for` NUL termination */
    if (len < sizeof(buf)) {
        size_t j;
        for (j = 0; j < len && s[j] != '\0'; j++) {
            buf[j] = s[j];
        }
        buf[j] = '\0';
    }

    /* 7. While-exit narrowing + scaling */
    char digits[201];
    while (value >= 100) {
        int k = (value % 100) * 2;
        digits[k] = 'a';
        digits[k + 1] = 'b';
        value /= 100;
    }
    if (value < 10) {
        buf[value] = '0';
    } else {
        int k2 = value * 2;
        digits[k2] = 'a';
        digits[k2 + 1] = 'b';
    }
}
"#;
        let report = analyze_c_units_array_bounds(&[("refined.c".into(), src.into())]);
        assert_eq!(
            report.verdict,
            RefinementVerdict::Safe,
            "expected all refined idioms to prove Safe, got: {:?}",
            report.diagnostics
        );
        assert_eq!(report.unsafe_accesses, 0);
        assert_eq!(report.unknown_accesses, 0);
    }

    #[test]
    fn proves_arrow_sizeof_multi_decl_do_while_label_nul_and_static_helper_safe() {
        let src = r#"
struct item {
    char type[256];
};

static inline int state_to_idx(int s) {
    switch (s) {
    case 1: return 0;
    case 2: return 1;
    default: return 2;
    }
}

void safe_patterns(struct item *v, int len, const char *str, int size, int st) {
    char buf[64];
    char digs[9];
    int encoders[2];
    int counts[3];
    int dno = 0, i = 1;
    int initialized = 0;
    int side;

    /* 1. Arrow member guard + C11 §6.3.1.8 unsigned sizeof comparison */
    if (v->len == 0 || v->len >= sizeof(buf)) {
        return;
    }
    buf[v->len] = '\0';

    /* 2. Signed int compared against sizeof(buf) - 1 (unsigned size_t) */
    if (len > sizeof(buf) - 1) {
        return;
    }
    buf[len] = '\0';

    /* 3. Comma-separated decl + while / do-while loop counter bounds */
    while (i < size && dno < 4) {
        digs[dno++] = str[i++];
    }
    dno = 0;
    do {
        digs[dno++] = str[0];
    } while (i < size && dno < 3);

    /* 4. C label `done:` + bounded increment in preceding `for` loop */
    for (side = 0; side < 2; side++) {
        if (st < 0) {
            goto done;
        }
        initialized++;
    }
done:
    for (side = 0; side < initialized; side++) {
        encoders[side] = 0;
    }

    /* 5. NUL-terminated byte array via memset + bounded strncpy + strlen scan */
    memset(buf, 0, sizeof(buf));
    if (v->len < sizeof(buf)) {
        strncpy(buf, str, v->len);
    } else {
        strncpy(buf, str, sizeof(buf) - 1);
    }
    for (size_t k = 0; k < strlen(buf); k++) {
        buf[k] = 'a';
    }

    /* 6. Intra-unit static helper constant return range */
    int idx = state_to_idx(st);
    counts[idx] = 1;

    /* 7. Struct field `type[256]` must not pollute local pointer `type` */
    char *type = (char *) str;
    type[st] = 'x';
}
"#;
        let qv = r#"
module contract;
#import std.contract.bounds;

extern fn strlen(s: ptr<const, u8>) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_strlen #s;
};
"#;
        let contracts =
            qcore_contract::array_bounds_contract::load_array_bounds_contracts(&BTreeMap::from([
                ("strlen.qv".into(), qv.into()),
            ]))
            .unwrap();
        let report = analyze_c_units_array_bounds_with_contracts(
            &[("safe_extra.c".into(), src.into())],
            &contracts,
        );
        assert_eq!(
            report.verdict,
            RefinementVerdict::Safe,
            "expected all sound idioms to prove Safe, got: {:?}",
            report.diagnostics
        );
        assert_eq!(report.unsafe_accesses, 0);
        assert_eq!(report.unknown_accesses, 0);
    }

    #[test]
    fn keeps_genuine_breakages_and_unbounded_strncpy_unknown_fail_closed() {
        let src = r#"
void genuine_breakages(const char *path, int i, int len, const char *src) {
    char user[256];
    char buf[16];
    char tmp[32];
    int digits = 9;

    /* 1. Unbounded length from pointer diff (blob.c pattern) */
    user[len] = '\0';

    /* 2. Signed clamp missing lower bound (maxminddb.c pattern) */
    int sz = i >= 16 ? 15 : i;
    buf[sz] = '\0';

    /* 3. Signed comparison against signed int (flb_parser.c pattern) */
    if (len < digits) {
        digits = len;
    }
    buf[digits + 2] = '\0';

    /* 4. Unbounded strncpy (writes full sizeof(tmp), may overwrite NUL) */
    memset(tmp, 0, sizeof(tmp));
    strncpy(tmp, src, sizeof(tmp));
    for (size_t k = 0; k < strlen(tmp); k++) {
        tmp[k] = 'x';
    }
    (void) path;
}
"#;
        let report = analyze_c_units_array_bounds(&[("breakages.c".into(), src.into())]);
        assert_eq!(report.verdict, RefinementVerdict::Unknown);
        assert_eq!(report.unsafe_accesses, 0);
        assert_eq!(
            report.unknown_accesses, 4,
            "all 4 genuine breakages must remain Unknown: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn short_circuit_conjuncts_narrow_and_disjuncts_stay_fail_closed() {
        let qv = r#"
module contract;
#import std.contract.bounds;

extern fn double_to_str(val: f64, out_buf: ptr<mut, u8>, buf_size: usize) -> i32
contract {
    requires array_bounds_contract_v1;
    quant #bounds {
        extent #out_buf >= #buf_size;
        ret_signed_le #buf_size;
    };
};

extern fn utf8_len(s: ptr<const, u8>) -> i32
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_range 1..6;
};
"#;
        let contracts =
            qcore_contract::array_bounds_contract::load_array_bounds_contracts(&BTreeMap::from([
                ("sc_bounds.qv".into(), qv.into()),
            ]))
            .unwrap();
        let ok_src = r#"
int trim_dot_zero(double val, const char *str) {
    char tmp[64];
    char ubuf[16];
    int len = double_to_str(val, tmp, sizeof(tmp));
    if (len > 2 && tmp[len - 2] == '.' && tmp[len - 1] == '0') {
        len -= 2;
    }
    int ulen = utf8_len(str);
    for (int i = 0; i < ulen; i++) {
        ubuf[i] = str[i];
    }
    return len;
}
"#;
        let ok = analyze_c_units_array_bounds_with_contracts(
            &[("ok_sc.c".into(), ok_src.into())],
            &contracts,
        );
        assert_eq!(
            ok.verdict,
            RefinementVerdict::Safe,
            "short-circuit && and ret_range must prove Safe: {:?}",
            ok.diagnostics
        );
        assert_eq!(ok.safe_accesses, 3);
        assert_eq!(ok.unknown_accesses, 0);

        // Disjunction `len > 2 || tmp[len - 2]` evaluates RHS when `len <= 2` (may be negative!).
        let bad_src = r#"
int bad_or(double val) {
    char tmp[64];
    int len = double_to_str(val, tmp, sizeof(tmp));
    if (len > 2 || tmp[len - 2] == '.') {
        return 1;
    }
    return 0;
}
"#;
        let bad = analyze_c_units_array_bounds_with_contracts(
            &[("bad_or.c".into(), bad_src.into())],
            &contracts,
        );
        assert_eq!(bad.verdict, RefinementVerdict::Unknown);
        assert_eq!(bad.unknown_accesses, 1);
    }

    #[test]
    fn type_keyed_struct_fields_and_static_helper_const_eval() {
        let ok_src = r#"
struct my_buf {
    uint32_t len;
};

static inline int pkt_hdr(int type, int length, char *buf) {
    int i = 0;
    uint8_t byte;
    buf[i] = (type << 4) | 0;
    i++;
    do {
        byte = length % 128;
        length = (length / 128);
        if (length > 0) {
            byte = (byte | 128);
        }
        buf[i] = byte;
        i++;
    } while (length > 0);
    return i;
}

int ok_cases(msgpack_object obj, struct my_buf *b) {
    char str_num[20];
    char tmp[16];
    char pkt[4] = {0, 0, 0, 0};

    if (obj.via.str.size > 19) {
        return -1;
    }
    str_num[obj.via.str.size] = '\0';

    if (b->len > 15) {
        return -1;
    }
    tmp[b->len] = '\0';

    int i = pkt_hdr(2, 2, pkt);
    pkt[i] = 0;
    i++;
    pkt[i] = 0;
    return 0;
}
"#;
        let ok = analyze_c_units_array_bounds(&[("type_and_helper_ok.c".into(), ok_src.into())]);
        assert_eq!(
            ok.verdict,
            RefinementVerdict::Safe,
            "type-keyed unsigned fields and const-arg static helper must prove Safe: {:?}",
            ok.diagnostics
        );
        assert_eq!(ok.safe_accesses, 4);
        assert_eq!(ok.unknown_accesses, 0);

        // Signed struct field `int size` and non-constant helper arg must stay Unknown.
        let unk_src = r#"
struct signed_buf {
    int size;
};

static inline int pkt_hdr(int type, int length, char *buf) {
    int i = 0;
    buf[i] = (type << 4) | 0;
    i++;
    do {
        length = (length / 128);
        i++;
    } while (length > 0);
    return i;
}

void unk_cases(struct signed_buf *s, int n) {
    char tmp[16];
    char pkt[4] = {0, 0, 0, 0};
    if (s->size > 15) {
        return;
    }
    tmp[s->size] = '\0';

    int i = pkt_hdr(2, n, pkt);
    pkt[i] = 0;
}
"#;
        let unk = analyze_c_units_array_bounds(&[("type_and_helper_unk.c".into(), unk_src.into())]);
        assert_eq!(unk.verdict, RefinementVerdict::Unknown);
        assert_eq!(unk.unknown_accesses, 2);
    }

    #[test]
    fn sha256_macro_ternary_clamp_while_fgets_and_ret_ptr_within() {
        let qv = r#"
module contract;
#import std.contract.bounds;

extern fn my_strptime(s: ptr<const, u8>, fmt: ptr<const, u8>, tm: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_ptr_within #s;
};

extern fn strlen(s: ptr<const, u8>) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_strlen #s;
};
"#;
        let contracts =
            qcore_contract::array_bounds_contract::load_array_bounds_contracts(&BTreeMap::from([
                ("ptr_within.qv".into(), qv.into()),
            ]))
            .unwrap();
        let src = r#"
static int parse_sub(char *str, int len) {
    char buf[16];
    int digits = 9;
    if (len < digits) {
        digits = len;
    }
    buf[digits + 2] = '\0';
    return digits;
}

int caller(const char *fmt, void *tm, int x) {
    char buf[64];
    unsigned char hash[SHA256_DIGEST_LENGTH];
    unsigned char entropy[32];
    int i;

    for (i = 0; i < SHA256_DIGEST_LENGTH; i++) {
        hash[i] ^= entropy[i];
    }

    /* Full ternary clamp proves Safe */
    int clamped = x < 0 ? 0 : (x >= 64 ? 63 : x);
    buf[clamped] = '\0';

    char *time_ptr = buf;
    size_t time_len = strlen(buf);
    char *p = my_strptime(time_ptr, fmt, tm);
    if (p == NULL) {
        return -1;
    }
    return parse_sub(p, time_len - (p - time_ptr));
}
"#;
        let ok = analyze_c_units_array_bounds_with_contracts(
            &[("fp_closures.c".into(), src.into())],
            &contracts,
        );
        assert_eq!(
            ok.verdict,
            RefinementVerdict::Safe,
            "SHA256_DIGEST_LENGTH, full ternary clamp, and ret_ptr_within must prove Safe: {:?}",
            ok.diagnostics
        );
        assert_eq!(ok.unknown_accesses, 0);
        assert_eq!(ok.unsafe_accesses, 0);

        // One-sided ternary clamp (`x >= 64 ? 63 : x`) still misses `x < 0` -> must stay Unknown.
        let one_sided = r#"
void half_clamp(int x) {
    char buf[64];
    int sz = x >= 64 ? 63 : x;
    buf[sz] = '\0';
}
"#;
        let unk = analyze_c_units_array_bounds(&[("half_clamp.c".into(), one_sided.into())]);
        assert_eq!(unk.verdict, RefinementVerdict::Unknown);
        assert_eq!(unk.unknown_accesses, 1);
        assert_eq!(unk.diagnostics[0].index_summary, "(-inf, 63]");
    }

    #[test]
    fn macro_foreach_loop_body_walks_guards_and_keeps_unguarded_unknown() {
        let ok_src = r#"
void foreach_guarded(void *list, const char *s) {
    size_t len;
    char tmp[32];
    mk_list_foreach(head, list) {
        const char *p = strchr(s, ' ');
        if (!p) {
            continue;
        }
        len = p - s;
        if (len >= sizeof(tmp)) {
            continue;
        }
        tmp[len] = '\0';
    }
}
"#;
        let ok = analyze_c_units_array_bounds(&[("foreach_ok.c".into(), ok_src.into())]);
        assert_eq!(
            ok.verdict,
            RefinementVerdict::Safe,
            "guarded subscript inside macro foreach loop must prove Safe: {:?}",
            ok.diagnostics
        );
        assert_eq!(ok.safe_accesses, 1);
        assert_eq!(ok.unknown_accesses, 0);

        let bad_src = r#"
void foreach_unguarded(void *list, const char *s) {
    size_t len;
    char tmp[32];
    mk_list_foreach(head, list) {
        const char *p = strchr(s, ' ');
        len = p - s;
        tmp[len] = '\0';
    }
}
"#;
        let bad = analyze_c_units_array_bounds(&[("foreach_bad.c".into(), bad_src.into())]);
        assert_eq!(bad.verdict, RefinementVerdict::Unknown);
        assert_eq!(bad.unknown_accesses, 1);
    }

    #[test]
    fn snprintf_realpath_strchr_x509_digest_and_const_expr_precedence() {
        let qv = r#"
module contract;
#import std.contract.bounds;

extern fn strchr(s: ptr<const, u8>, c: i32) -> ptr<mut, u8>
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_ptr_within #s;
};

extern fn __builtin_strchr(s: ptr<const, u8>, c: i32) -> ptr<mut, u8>
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_ptr_within #s;
};

extern fn strlen(s: ptr<const, u8>) -> usize
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_strlen #s;
};

extern fn X509_digest(
    data: ptr<const, u8>,
    md_type: ptr<const, u8>,
    md: ptr<mut, u8>,
    len: ptr<mut, u32>
) -> i32
contract {
    requires array_bounds_contract_v1;
    quant #bounds out_range #len, 0..64;
};
"#;
        let contracts =
            qcore_contract::array_bounds_contract::load_array_bounds_contracts(&BTreeMap::from([
                ("fp_postconditions.qv".into(), qv.into()),
            ]))
            .unwrap();
        let ok_src = r#"
#define PATH_MAX 4096
#define INET6_ADDRSTRLEN 46

void ok_postconditions(const char *path, const char *out_host, const void *cert, const void *md) {
    char tmp[64];
    char canonical_root[PATH_MAX];
    char canonical_path[PATH_MAX];
    char addr_buf[INET6_ADDRSTRLEN];
    unsigned char digest[EVP_MAX_MD_SIZE];
    char hex[EVP_MAX_MD_SIZE * 2 + 1];
    unsigned int digest_len = 0;

    /* 1. snprintf NUL-terminates within sizeof(tmp) -> strlen(tmp) in [0, 63] */
    snprintf(tmp, sizeof(tmp), "%s", path);
    size_t tlen = strlen(tmp);
    if (tlen > 0 && tmp[tlen - 1] == '/') {
        tmp[tlen - 1] = '\0';
    }

    /* 2. realpath NUL-terminates canonical_root */
    if (realpath(path, canonical_root) != NULL) {
        size_t rlen = strlen(canonical_root);
        if (canonical_path[rlen] == '/') {
            canonical_path[rlen] = '\0';
        }
    }

    /* 3. strchr ptr_within -> zone_id - out_host >= 0 */
    const char *zone_id = strchr(out_host, '%');
    if (zone_id != NULL) {
        int len = zone_id - out_host;
        if (len < INET6_ADDRSTRLEN) {
            addr_buf[len] = '\0';
        }
    }

    /* 4. X509_digest out_range 0..64 + EVP_MAX_MD_SIZE * 2 + 1 == 129 */
    X509_digest(cert, md, digest, &digest_len);
    for (int i = 0; i < (int) digest_len; i++) {
        snprintf(&hex[i * 2], 3, "%02X", digest[i]);
    }
    hex[digest_len * 2] = '\0';
}
"#;
        let ok = analyze_c_units_array_bounds_with_contracts(
            &[("ok_post.c".into(), ok_src.into())],
            &contracts,
        );
        assert_eq!(
            ok.verdict,
            RefinementVerdict::Safe,
            "snprintf/realpath/strchr/X509_digest must prove Safe: {:?}",
            ok.diagnostics
        );
        assert_eq!(ok.unknown_accesses, 0);

        // `vsnprintf` return-as-index (cmt_log.c / ctr_log.c real OOB bug) must stay Unknown!
        let bad_vsnprintf = r#"
void cmt_log_bug(const char *fmt, void *args) {
    char buf[256];
    int ret = vsnprintf(buf, 255, fmt, args);
    if (ret >= 0) {
        buf[ret] = '\0';
    }
}
"#;
        let bad = analyze_c_units_array_bounds_with_contracts(
            &[("cmt_log_bug.c".into(), bad_vsnprintf.into())],
            &contracts,
        );
        assert_eq!(bad.verdict, RefinementVerdict::Unknown);
        assert_eq!(bad.unknown_accesses, 1);

        // Clang `-E` preprocessed `((void *)0)` NULL checks + early-exit `realpath == ((void *)0)`.
        let preprocessed_src = r#"
#define PATH_MAX 4096
#define INET6_ADDRSTRLEN 46

int preprocessed_null_checks(const char *root, const char *out_host) {
    char canonical_root[PATH_MAX];
    char canonical_path[PATH_MAX];
    char addr_buf[INET6_ADDRSTRLEN];

    if (realpath(root, canonical_root) == ((void *)0)) {
        return -1;
    }
    size_t root_len = strlen(canonical_root);
    if (root_len > 1 && canonical_path[root_len] != '/') {
        return -1;
    }

    const char *zone_id = __builtin_strchr(out_host, '%');
    if (zone_id != ((void *)0)) {
        int len = zone_id - out_host;
        if (len < INET6_ADDRSTRLEN) {
            addr_buf[len] = '\0';
        }
    }
    return 0;
}
"#;
        let prep = analyze_c_units_array_bounds_with_contracts(
            &[("preprocessed_null.c".into(), preprocessed_src.into())],
            &contracts,
        );
        assert_eq!(
            prep.verdict,
            RefinementVerdict::Safe,
            "preprocessed ((void *)0) realpath/strchr checks must prove Safe: {:?}",
            prep.diagnostics
        );
        assert_eq!(prep.unknown_accesses, 0);
    }

    #[test]
    fn scoped_define_undef_if0_stripping_and_one_past_end_addr_of() {
        // 1. Function-scoped `#define` / `#undef` with different values per function
        //    (like librdkafka `tests/0081-admin.c` `MY_CONFRES_CNT`).
        let scoped_src = r#"
static void f1(void) {
#define MY_CNT 3
    int arr[MY_CNT];
    int ci = 0;
    arr[ci] = 1;
    ci++;
    arr[ci] = 2;
    ci++;
    arr[ci] = 3;
#undef MY_CNT
}

static void f2(void) {
#define MY_CNT 1
    int arr[MY_CNT];
    arr[0] = 42;
#undef MY_CNT
}
"#;
        let scoped = analyze_c_units_array_bounds(&[("scoped.c".into(), scoped_src.into())]);
        assert_eq!(
            scoped.verdict,
            RefinementVerdict::Safe,
            "function-scoped #define/#undef must not bleed across functions: {:?}",
            scoped.diagnostics
        );
        assert_eq!(scoped.unsafe_accesses, 0);

        // 2. `#if 0` dead block containing out-of-bounds code must be skipped,
        //    while `#else` active code is still checked.
        let if0_src = r#"
static void sha_demo(void) {
    unsigned char finalcount[8];
#if 0
    finalcount[99] = 0;
    unsigned char *fcp = &finalcount[8];
#else
    for (int i = 0; i < 8; i++) {
        finalcount[i] = 0;
    }
#endif
}
"#;
        let if0 = analyze_c_units_array_bounds(&[("sha.c".into(), if0_src.into())]);
        assert_eq!(
            if0.verdict,
            RefinementVerdict::Safe,
            "{:?}",
            if0.diagnostics
        );
        assert_eq!(if0.unsafe_accesses, 0);

        // 3. ISO C §6.5.6p8: `&arr[N]` is Safe, `&arr[N + 1]` is Unsafe, and
        //    plain `arr[N]` (dereference) remains Unsafe.
        let addr_ok = r#"
static unsigned char *end_ptr(void) {
    unsigned char buf[8];
    unsigned char *p = &buf[8];
    return p;
}
"#;
        let ok = analyze_c_units_array_bounds(&[("addr_ok.c".into(), addr_ok.into())]);
        assert_eq!(ok.verdict, RefinementVerdict::Safe, "{:?}", ok.diagnostics);

        let addr_bad = r#"
static unsigned char *past_end_ptr(void) {
    unsigned char buf[8];
    unsigned char *p = &buf[9];
    return p;
}
"#;
        let bad_addr = analyze_c_units_array_bounds(&[("addr_bad.c".into(), addr_bad.into())]);
        assert_eq!(bad_addr.verdict, RefinementVerdict::Unsafe);
        assert_eq!(bad_addr.unsafe_accesses, 1);

        let deref_bad = r#"
static unsigned char deref_end(void) {
    unsigned char buf[8];
    return buf[8];
}
"#;
        let bad_deref = analyze_c_units_array_bounds(&[("deref_bad.c".into(), deref_bad.into())]);
        assert_eq!(bad_deref.verdict, RefinementVerdict::Unsafe);
        assert_eq!(bad_deref.unsafe_accesses, 1);
    }

    #[test]
    fn v2_summary_verdict_conversion_event_loop_and_shift_refinements() {
        use qcore_schemas::verdict::Verdict;

        let src = r#"
struct ev_loop {
    unsigned int n_events;
};

void ok_unsigned_mod(unsigned int i) {
    char buf[32];
    buf[i % 32] = 0;
}

void ok_bitmask(unsigned int i) {
    char buf[16];
    buf[i & 15] = 0;
}

void ok_unsigned_shift(uint32_t x) {
    char buf[16];
    buf[x >> 28] = 0;
}

void ok_event_loop_clamped(struct ev_loop *evl) {
    int events[256];
    if (evl->n_events > 256) {
        evl->n_events = 256;
    }
    for (unsigned int i = 0; i < evl->n_events; i++) {
        events[i] = 1;
    }
}

void ok_bounded_cap_loop(__SIZE_TYPE__ count) {
    int events[256];
    for (__SIZE_TYPE__ i = 0; i < count && i < 256; i++) {
        events[i] = 1;
    }
}

void unk_signed_mod(int i) {
    char buf[32];
    buf[i % 32] = 0;
}

void unk_signed_shift(int x) {
    char buf[16];
    buf[x >> 28] = 0;
}

void unsafe_oob(void) {
    char buf[32];
    buf[32] = 0;
}
"#;
        let report = analyze_c_units_array_bounds(&[("v2_unit.c".into(), src.into())]);
        assert_eq!(report.to_verdict(), Verdict::Unsafe);
        let summary = report.summary();
        assert_eq!(summary.verdict, Verdict::Unsafe);
        assert_eq!(summary.checked_functions, 8);
        assert_eq!(summary.safe_accesses, 5);
        assert_eq!(summary.unknown_accesses, 2);
        assert_eq!(summary.unsafe_accesses, 1);

        let per_fn = report.per_function_verdicts();
        assert_eq!(per_fn.get("ok_unsigned_mod"), Some(&Verdict::Safe));
        assert_eq!(per_fn.get("ok_bitmask"), Some(&Verdict::Safe));
        assert_eq!(per_fn.get("ok_unsigned_shift"), Some(&Verdict::Safe));
        assert_eq!(per_fn.get("ok_event_loop_clamped"), Some(&Verdict::Safe));
        assert_eq!(per_fn.get("ok_bounded_cap_loop"), Some(&Verdict::Safe));
        assert_eq!(per_fn.get("unk_signed_mod"), Some(&Verdict::Unknown));
        assert_eq!(per_fn.get("unk_signed_shift"), Some(&Verdict::Unknown));
        assert_eq!(per_fn.get("unsafe_oob"), Some(&Verdict::Unsafe));
        assert_eq!(report.function_verdict("unsafe_oob"), Some(Verdict::Unsafe));
    }

    #[test]
    fn const_n_guarded_byte_lookup_bitmask_shift_and_mod_narrowing() {
        use qcore_schemas::verdict::Verdict;

        let src = r#"
static const unsigned char base64_dec_map[128] = { 0 };
static const char hex_table[16] = "0123456789abcdef";

int ok_base64_early_return(const unsigned char *src, __SIZE_TYPE__ i) {
    if (src[i] > 127) {
        return -1;
    }
    return base64_dec_map[src[i]];
}

int ok_base64_short_circuit_or_and_fallthrough(const unsigned char *src, __SIZE_TYPE__ i) {
    if (src[i] > 127 || base64_dec_map[src[i]] == 127) {
        return -1;
    }
    if (base64_dec_map[src[i]] < 64) {
        return 1;
    }
    return 0;
}

int ok_base64_ge_128_and_deref(const unsigned char *src, __SIZE_TYPE__ i) {
    if (src[i] >= 128) {
        return -1;
    }
    int a = base64_dec_map[src[i]];
    if (*src > 127) {
        return -1;
    }
    return a + base64_dec_map[*src];
}

int ok_table256_byte_elem(const unsigned char *src, const char *raw, __SIZE_TYPE__ i) {
    unsigned char t[256];
    t[src[i]] = 1;
    t[(unsigned char) *raw] = 2;
    return t[*src];
}

int unk_base64_unguarded(const unsigned char *src, __SIZE_TYPE__ i) {
    return base64_dec_map[src[i]];
}

int unk_base64_invalidated_after_inc(const unsigned char *src, __SIZE_TYPE__ i) {
    if (src[i] > 127) {
        return -1;
    }
    i++;
    return base64_dec_map[src[i]];
}

int unk_base64_signed_char_only_upper_guard(const char *src, __SIZE_TYPE__ i) {
    if (src[i] > 127) {
        return -1;
    }
    return base64_dec_map[src[i]];
}

char ok_hex_mask_and_shift(char b, const char *p) {
    char lo = hex_table[b & 0x0F];
    char hi = hex_table[(unsigned char) b >> 4];
    char phi = hex_table[(unsigned char) *p >> 4];
    return lo + hi + phi;
}

char unk_hex_mask_too_wide(int b) {
    return hex_table[b & 0x1F];
}

char unk_hex_signed_shift(int b) {
    return hex_table[b >> 4];
}

int ok_mod_unsigned(unsigned int idx) {
    int table[8];
    table[idx % 8] = 1;
    return table[idx * 3 % 8];
}

int unk_mod_signed(int idx) {
    int table[8];
    return table[idx % 8];
}
"#;
        let report = analyze_c_units_array_bounds(&[("const_n_narrowing.c".into(), src.into())]);
        let per_fn = report.per_function_verdicts();

        assert_eq!(
            per_fn.get("ok_base64_early_return"),
            Some(&Verdict::Safe),
            "{:?}",
            report.diagnostics
        );
        assert_eq!(
            per_fn.get("ok_base64_short_circuit_or_and_fallthrough"),
            Some(&Verdict::Safe),
            "{:?}",
            report.diagnostics
        );
        assert_eq!(
            per_fn.get("ok_base64_ge_128_and_deref"),
            Some(&Verdict::Safe),
            "{:?}",
            report.diagnostics
        );
        assert_eq!(
            per_fn.get("ok_table256_byte_elem"),
            Some(&Verdict::Safe),
            "{:?}",
            report.diagnostics
        );
        assert_eq!(
            per_fn.get("ok_hex_mask_and_shift"),
            Some(&Verdict::Safe),
            "{:?}",
            report.diagnostics
        );
        assert_eq!(
            per_fn.get("ok_mod_unsigned"),
            Some(&Verdict::Safe),
            "{:?}",
            report.diagnostics
        );

        // Fail-closed checks: every unproved case must stay Unknown (never Safe).
        assert_eq!(per_fn.get("unk_base64_unguarded"), Some(&Verdict::Unknown));
        assert_eq!(
            per_fn.get("unk_base64_invalidated_after_inc"),
            Some(&Verdict::Unknown)
        );
        assert_eq!(
            per_fn.get("unk_base64_signed_char_only_upper_guard"),
            Some(&Verdict::Unknown)
        );
        assert_eq!(per_fn.get("unk_hex_mask_too_wide"), Some(&Verdict::Unknown));
        assert_eq!(per_fn.get("unk_hex_signed_shift"), Some(&Verdict::Unknown));
        assert_eq!(per_fn.get("unk_mod_signed"), Some(&Verdict::Unknown));
        assert_eq!(report.unsafe_accesses, 0);
    }

    #[test]
    fn generic_strchr_bool_index_and_two_pass_base64_prove_safe_while_vsnprintf_stays_unknown() {
        let qv = r#"
#import std.contract.bounds;
extern fn strchr(s: ptr<const, u8>, c: i32) -> ptr<mut, u8>
contract {
    requires array_bounds_contract_v1;
    quant #bounds ret_ptr_within #s;
};
"#;
        let contracts =
            qcore_contract::array_bounds_contract::load_array_bounds_contracts(&BTreeMap::from([
                ("strchr.qv".into(), qv.into()),
            ]))
            .expect("parse strchr contract");

        let src = r#"
static const unsigned char base64_dec_map[128] = { 0 };
static const int mon_lengths[2] = { 31, 31 };

void ok_generic_strchr_addr_buf(const char *out_host) {
    char *zone_id;
    char addr_buf[46];
    int len;
    if (out_host && out_host[0] != '[') {
        zone_id = _Generic (0 ? (out_host) : (void *) 1,
            const void *: (const char *) (strchr (out_host, '%')),
            default: strchr (out_host, '%'));
        if (zone_id) {
            len = zone_id - out_host;
            if (len < 46) {
                addr_buf[len] = '\0';
            }
        }
    }
}

int ok_bool_isleap_index(int year) {
    return mon_lengths[(((year) % 4) == 0 && (((year) % 100) != 0 || ((year) % 400) == 0))];
}

int ok_two_pass_base64_decode(const unsigned char *src, size_t slen) {
    size_t i, n;
    unsigned int j, x;
    for (i = n = j = 0; i < slen; i++) {
        x = 0;
        while (i < slen && src[i] == ' ') {
            ++i;
            ++x;
        }
        if (i == slen)
            break;
        if ((slen - i) >= 2 && src[i] == '\r' && src[i + 1] == '\n')
            continue;
        if (src[i] == '\n')
            continue;
        if (x != 0)
            return -1;
        if (src[i] > 127 || base64_dec_map[src[i]] == 127)
            return -1;
        n++;
    }
    for (j = 3, n = x = 0; i > 0; i--, src++) {
        if (*src == '\r' || *src == '\n' || *src == ' ')
            continue;
        j -= (base64_dec_map[*src] == 64);
        x = (x << 6) | (base64_dec_map[*src] & 0x3F);
    }
    return (int)x;
}

void unk_vsnprintf_truncation_bug(const char *fmt, void *args) {
    char buf[256];
    int ret = vsnprintf(buf, 255, fmt, args);
    if (ret >= 0) {
        buf[ret] = '\0';
    }
}
"#;
        let report = analyze_c_units_array_bounds_with_contracts(
            &[("fb_cases.c".into(), src.into())],
            &contracts,
        );
        let per_fn = &report.function_verdicts;
        assert_eq!(
            per_fn.get("ok_generic_strchr_addr_buf"),
            Some(&RefinementVerdict::Safe),
            "glibc C23 _Generic(strchr) ptr_within must prove Safe: {:?}",
            report.diagnostics
        );
        assert_eq!(
            per_fn.get("ok_bool_isleap_index"),
            Some(&RefinementVerdict::Safe),
            "C boolean index into [2] must prove Safe: {:?}",
            report.diagnostics
        );
        assert_eq!(
            per_fn.get("ok_two_pass_base64_decode"),
            Some(&RefinementVerdict::Safe),
            "two-pass validated prefix base64_dec_map[*src] must prove Safe: {:?}",
            report.diagnostics
        );
        assert_eq!(
            per_fn.get("unk_vsnprintf_truncation_bug"),
            Some(&RefinementVerdict::Unknown),
            "unclamped vsnprintf return index must stay Unknown (fail-closed)"
        );
    }
}
