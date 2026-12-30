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
pub use qcore_core::array_refinement::{
    ArrayExtent, IndexRefinement, RefinementVerdict, SnprintfOverrunPrecondition,
};

use crate::index_invalidation::{self, IntType};
use crate::legacy_c::{
    ConditionalDirective, ConditionalMark, Token, matching, tokenize_with_conditionals,
};

/// Card ARRAY-BOUNDS-INDEX-INVALIDATION: what ends a known range.
mod events;
use events::validated_prefix;

fn is_ident(s: &str) -> bool {
    crate::composable_syntax::is_c_non_keyword_ident(s)
}

/// One fixed-size array declaration visible in scope.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ArrayDecl {
    extent: u64,
    /// Trailing dimensions for multi-dimensional arrays (`T a[M][N]` -> `[Some(N)]`;
    /// `None` when an inner dimension's extent is not a known constant).
    inner_extents: Vec<Option<u64>>,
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

/// `name -> (parameters, body, integer return type)`.
type StaticHelperMap = BTreeMap<String, (Vec<String>, Vec<Token>, Option<IntType>)>;
type StructFieldTypes = BTreeMap<(String, String), (IndexRefinement, Option<IntType>)>;
type StaticCallArgsCollector = Rc<std::cell::RefCell<BTreeMap<String, Vec<IndexRefinement>>>>;
/// Per-callee list of reachable intra-unit call-site string-literal argument
/// vectors (`callee_name -> [[Some("..."), None, ...], ...]`).
type CallerStrArgsMap = BTreeMap<String, Vec<Vec<Option<String>>>>;
type CallerStrArgsCollector = Rc<std::cell::RefCell<CallerStrArgsMap>>;

/// Provenance of a scalar variable initialized or assigned from C99 §7.21.6.5
/// `snprintf`/`vsnprintf` (card `LOG-VSNPRINTF-RET-OVERRUN-ROUTE`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct SnprintfRetOrigin {
    /// Proved lower bound on the C99 would-be output length when the call
    /// succeeds (`None` when the format/arguments have no proved lower bound).
    min_would_be_len: Option<i128>,
    /// True iff no unproved/nullable callback or external reachability guard
    /// (such as `if (!ctx->log_cb) return;`) gated reaching the call site.
    reachable_without_unproved_guard: bool,
}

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
    /// Pointer locals that were assigned from a fixed-size array (even if later
    /// offset or reassigned), so `p[i]` / `*(p + i)` stays inventoried fail-closed
    /// as `Unknown` when the exact `ptr_alias` is lost.
    may_alias_arrays: BTreeMap<String, String>,
    /// Variables holding `strlen(base)` (`base -> len_var`).
    str_len_of: BTreeMap<String, String>,
    /// `p -> (n, max)`: a loop tested `0 <= p[k] <= max` for every `k < n`.
    /// Like every bound of an element, it ends with the next event.
    validated_prefixes: BTreeMap<String, (String, i128)>,
    /// Intra-unit `static` helper functions whose every `return` yields a constant
    /// integer within `[lo, hi]`.
    static_ret_ranges: Rc<BTreeMap<String, (i128, i128)>>,
    /// Intra-unit `static` helper functions available for bounded constant-arg
    /// evaluation: `name -> (param_names, body_tokens)`.
    static_helpers: Rc<StaticHelperMap>,
    /// In-unit `struct`/`typedef struct` scalar field base types:
    /// `(struct_or_typedef_name, field_name) -> (base range, integer type)`.
    struct_field_types: Rc<StructFieldTypes>,
    /// Optional collector populated during pass 1 to record joined argument
    /// refinements at every direct call to an intra-unit `static` function.
    static_call_args: Option<StaticCallArgsCollector>,
    /// The values of each line's character constants, which the shared lexer
    /// reads as `__qcore_literal__`.
    line_char_literals: Rc<BTreeMap<usize, Vec<i128>>>,
    /// What a pointer or a callee may reach in this function.
    facts: Rc<events::FunctionFacts>,
    /// The state at the enclosing `switch`, where each `case` may be entered.
    switch_entry: Option<Rc<FlowState>>,
    /// States the enclosing statement's `break`s and `continue`s carry out.
    breaks: Option<events::JumpExit>,
    continues: Option<events::JumpExit>,
    gotos: events::Jumps,
    /// Card ARRAY-BOUNDS-AUDIT-TIME: settled inner-loop heads cached across
    /// outer-loop passes so nested loops converge without exponential re-walks.
    loop_cache: events::LoopCache,
    /// True while inside a trial pass of an enclosing loop's fixpoint search,
    /// where diagnostics and static call-arg summaries are discarded.
    in_trial: bool,
    /// Card `LOG-VSNPRINTF-RET-OVERRUN-ROUTE`: scalar variables holding the
    /// return value of C99 `snprintf`/`vsnprintf` until reassigned or
    /// invalidated.
    snprintf_rets: BTreeMap<String, SnprintfRetOrigin>,
    /// True when the current path passed through an unproved external/callback
    /// reachability guard (e.g. `if (!ctx->log_cb) return;` or `if (cb)`).
    /// Blocks promoting an unguarded `snprintf`/`vsnprintf` write to `Unsafe`.
    gated_by_unproved_guard: bool,
    /// Decoded C string literals keyed by absolute token index in the unit's
    /// token stream (`__qcore_literal__` tokens).
    token_string_literals: Rc<BTreeMap<usize, String>>,
    /// Pass-1 collector for intra-unit call-site string-literal arguments.
    caller_str_args_collector: Option<CallerStrArgsCollector>,
    /// Pass-2 read-only map of reachable intra-unit call-site string-literal
    /// arguments per callee.
    caller_str_args: Rc<CallerStrArgsMap>,
    /// Parameter names of the function currently being analyzed (in order).
    param_names: Rc<Vec<String>>,
    /// Whether the function currently being analyzed is variadic (`...`).
    is_variadic: bool,
    /// Set of function names defined in the current translation unit.
    unit_func_names: Rc<BTreeSet<String>>,
}

impl FlowState {
    fn join_with(&mut self, other: &Self) {
        let keys: Vec<String> = self.vars.keys().cloned().collect();
        for k in keys {
            if let Some(other_ref) = other.vars.get(&k) {
                if let Some(my_ref) = self.vars.get_mut(&k) {
                    *my_ref = my_ref.join(other_ref);
                }
            } else if events::is_memory_path(&k) {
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
        for (k, v) in &other.may_alias_arrays {
            self.may_alias_arrays
                .entry(k.clone())
                .or_insert_with(|| v.clone());
        }
        self.str_len_of
            .retain(|k, v| other.str_len_of.get(k) == Some(v));
        self.validated_prefixes
            .retain(|k, v| other.validated_prefixes.get(k) == Some(v));
        let snp_keys: Vec<String> = self.snprintf_rets.keys().cloned().collect();
        for k in snp_keys {
            match (self.snprintf_rets.get(&k), other.snprintf_rets.get(&k)) {
                (Some(a), Some(b)) => {
                    let min_would_be_len = match (a.min_would_be_len, b.min_would_be_len) {
                        (Some(x), Some(y)) => Some(x.min(y)),
                        _ => None,
                    };
                    let reachable_without_unproved_guard =
                        a.reachable_without_unproved_guard && b.reachable_without_unproved_guard;
                    self.snprintf_rets.insert(
                        k,
                        SnprintfRetOrigin {
                            min_would_be_len,
                            reachable_without_unproved_guard,
                        },
                    );
                }
                _ => {
                    self.snprintf_rets.remove(&k);
                }
            }
        }
        self.gated_by_unproved_guard |= other.gated_by_unproved_guard;
    }

    /// Join another preprocessor conditional arm into `self`, conservatively
    /// intersecting array declarations (keeping the smaller extent when both
    /// arms declare the same array name).
    fn join_conditional_arm(&mut self, other: &Self) {
        self.join_with(other);
        self.arrays.retain(|name, decl| {
            if let Some(other_decl) = other.arrays.get(name) {
                decl.extent = decl.extent.min(other_decl.extent);
                let max_dims = decl.inner_extents.len().max(other_decl.inner_extents.len());
                let mut joined_inner = Vec::with_capacity(max_dims);
                for d in 0..max_dims {
                    let ext = match (
                        decl.inner_extents.get(d).copied().flatten(),
                        other_decl.inner_extents.get(d).copied().flatten(),
                    ) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        _ => None,
                    };
                    joined_inner.push(ext);
                }
                decl.inner_extents = joined_inner;
                decl.is_byte_elem = decl.is_byte_elem && other_decl.is_byte_elem;
                decl.elem_refinement = match (&decl.elem_refinement, &other_decl.elem_refinement) {
                    (Some(a), Some(b)) => Some(a.join(b)),
                    _ => None,
                };
                true
            } else {
                false
            }
        });
    }

    /// Fail-closed widening used when an unbalanced or mid-statement
    /// preprocessor conditional prevents clean per-arm joining.
    fn widen_for_conditional(&mut self) {
        let keys: Vec<String> = self.vars.keys().cloned().collect();
        for k in keys {
            if events::is_memory_path(&k) {
                self.vars.remove(&k);
            } else if let Some(base) = self.base_types.get(&k).cloned() {
                self.vars.insert(k, base);
            } else {
                self.vars.insert(k, IndexRefinement::top());
            }
        }
        self.nul_terminated.clear();
        self.ptr_within.clear();
        self.non_null_ptrs.clear();
        self.ptr_alias.clear();
        self.str_len_of.clear();
        self.validated_prefixes.clear();
        self.snprintf_rets.clear();
        self.gated_by_unproved_guard = true;
    }

    /// Enter a `case`: from the statement before, or from the `switch`.
    fn enter_case(&mut self) {
        match self.switch_entry.clone() {
            Some(entry) => self.join_with(&entry),
            None => self.vars.clear(),
        }
    }

    /// Leave the scope of `inner`: what holds there of names both know.
    fn leave_scope(&mut self, inner: Self) {
        let mut inner = inner;
        inner.arrays = std::mem::take(&mut self.arrays);
        inner.breaks = self.breaks.take();
        inner.continues = self.continues.take();
        *self = inner;
    }

    fn reset_var(&mut self, name: &str) {
        let base = self
            .base_types
            .get(name)
            .cloned()
            .unwrap_or_else(IndexRefinement::top);
        self.vars.insert(name.to_owned(), base);
        self.snprintf_rets.remove(name);
        self.invalidate_paths_using(name);
    }

    /// Invalidate cached dereference/subscript path refinements (e.g. `*src`,
    /// `src[i]`) that depend on `var` when `var` is mutated.
    fn invalidate_paths_using(&mut self, var: &str) {
        self.validated_prefixes
            .retain(|pointer, (length, _)| pointer != var && length != var);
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
        self.vars.retain(|k, _| !events::is_memory_path(k));
        self.validated_prefixes.clear();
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
    state.element_range(base_name)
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
            .map(|(base, _)| base.clone());
    }
    None
}

/// Collect scalar field types from top-level `struct Name { ... };` and
/// `typedef struct [Tag] { ... } Alias;` declarations in the translation unit.
fn collect_struct_field_types(tokens: &[Token]) -> StructFieldTypes {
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
                                let ty = IntType::of_words(&ftype);
                                for sname in &names {
                                    let key = (sname.clone(), fname.clone());
                                    out.entry(key)
                                        .and_modify(|known: &mut (_, Option<IntType>)| {
                                            // Two definitions of one name.
                                            if *known != (base.clone(), ty) {
                                                *known = (IndexRefinement::top(), None);
                                            }
                                        })
                                        .or_insert_with(|| (base.clone(), ty));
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
                    let ret = declared_return_type(&tokens[header_start..idx]);
                    out.insert(tokens[idx].text.clone(), (param_names, body, ret));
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

/// The integer type a definition's header declares it returns.
fn declared_return_type(header: &[Token]) -> Option<IntType> {
    let words: Vec<&str> = header
        .iter()
        .map(|t| t.text.as_str())
        .filter(|word| !matches!(*word, "static" | "inline" | "__inline" | "const"))
        .collect();
    IntType::of_words(&words)
}

/// `value` when `ty` holds it on every target; an unknown type holds `0..=127`.
fn held_value(value: i128, ty: Option<IntType>) -> Option<i128> {
    let exact = IndexRefinement::exact(value);
    match ty {
        Some(ty) => (index_invalidation::converted(&exact, None, ty) == exact).then_some(value),
        None => (0..=127).contains(&value).then_some(value),
    }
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
        env.insert(p.clone(), val.and_then(|v| held_value(v, None)));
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
                    // A later plain assignment has no type to read here.
                    let ty = declared_return_type(&stmt[..eq - 1]);
                    env.insert(name, val.and_then(|v| held_value(v, ty)));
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
        let outer_disabled = stack.contains(&PpFrame::DisabledIf0);
        let mut emit_line = !outer_disabled;
        let mut replacement: Option<String> = None;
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
                emit_line = !stack.contains(&PpFrame::DisabledIf0);
            } else if dir.strip_prefix("else").is_some_and(|r| {
                r.is_empty() || r.starts_with(char::is_whitespace) || r.starts_with('/')
            }) {
                if let Some(top) = stack.last_mut() {
                    match *top {
                        PpFrame::DisabledIf0 => {
                            *top = PpFrame::ActiveAfterIf0;
                            emit_line = false;
                        }
                        PpFrame::ActiveAfterIf0 => {
                            *top = PpFrame::DisabledIf0;
                            emit_line = false;
                        }
                        PpFrame::Normal => {
                            emit_line = !outer_disabled;
                        }
                    }
                }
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
                let outer_before_top_disabled =
                    stack.len() > 1 && stack[..stack.len() - 1].contains(&PpFrame::DisabledIf0);
                if let Some(top) = stack.last_mut() {
                    match *top {
                        PpFrame::DisabledIf0 => {
                            if cond == "0" {
                                emit_line = false;
                            } else {
                                *top = PpFrame::Normal;
                                if !outer_before_top_disabled {
                                    replacement = Some(format!("#if{after}"));
                                    emit_line = true;
                                } else {
                                    emit_line = false;
                                }
                            }
                        }
                        PpFrame::ActiveAfterIf0 => {
                            *top = PpFrame::DisabledIf0;
                            emit_line = false;
                        }
                        PpFrame::Normal => {
                            emit_line = !outer_before_top_disabled;
                        }
                    }
                }
            } else if dir.strip_prefix("endif").is_some_and(|r| {
                r.is_empty() || r.starts_with(char::is_whitespace) || r.starts_with('/')
            }) {
                let popped = stack.pop();
                if matches!(popped, Some(PpFrame::DisabledIf0 | PpFrame::ActiveAfterIf0)) {
                    emit_line = false;
                } else {
                    emit_line = !stack.contains(&PpFrame::DisabledIf0);
                }
            }
        }
        if emit_line {
            if let Some(rep) = replacement {
                out.push_str(&rep);
            } else {
                out.push_str(raw_line);
            }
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
    match crate::composable_syntax::split_balanced_ranges(
        tokens,
        |tok| tok.text.as_str(),
        crate::composable_syntax::SyntaxBudget::default(),
    ) {
        Ok(ranges) => ranges
            .into_iter()
            .filter(|(start, end)| start < end)
            .map(|(start, end)| &tokens[start..end])
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Extract a canonical key for a variable, member-access chain (`x`, `a.b.c`,
/// `a->b.c`), simple dereference (`*src`), or simple subscript (`src[i]`, `src[0]`).
fn extract_path_key(tokens: &[Token]) -> Option<String> {
    let slice = crate::composable_syntax::strip_outer_parens_in(
        tokens,
        |t| t.text.as_str(),
        crate::composable_syntax::SyntaxBudget::default(),
    )
    .ok()?;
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
        {
            let cast_tokens: Vec<&str> = slice[1..close].iter().map(|t| t.text.as_str()).collect();
            // A cast binds tighter than any binary operator (C11 §6.5.4).
            if let Some(cast_base) = base_refinement_for_type(&cast_tokens)
                && events::is_unary_expression(&slice[close + 1..])
            {
                let inner = eval_index_expr(&slice[close + 1..], state, defines, contracts);
                // C11 §6.3.1.3: only a value the type holds keeps its range.
                return match IntType::of_words(&cast_tokens) {
                    Some(to) => index_invalidation::converted(
                        &inner,
                        state.expr_type(&slice[close + 1..]),
                        to,
                    ),
                    None => cast_base,
                };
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
        if let Some((params, body, ret)) = state.static_helpers.get(callee) {
            let args = split_call_args(&slice[2..slice.len() - 1]);
            if args.len() == params.len()
                && let Some(val) =
                    eval_static_helper_call(params, body, &args, state, defines, contracts)
                        .and_then(|val| held_value(val, *ret))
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
        let args = split_call_args(&slice[2..slice.len() - 1]);
        // C99 §7.21.6.5: `snprintf`/`vsnprintf` return `< 0` on encoding error
        // or the would-be length up to `INT_MAX`, unbounded by the buffer size
        // argument (card `LOG-VSNPRINTF-RET-OVERRUN-ROUTE`).
        if matches!(callee, "snprintf" | "vsnprintf") && !state.facts.is_defined_function(callee) {
            return IndexRefinement::snprintf_return();
        }
        let bound_spec = (!state.facts.is_defined_function(callee))
            .then(|| {
                contracts.ret_bound_param_of(callee).or_else(|| {
                    let (arity, idx, strict_lt, may_be_neg_one) =
                        index_invalidation::builtin_ret_bound_param(callee)?;
                    (args.len() == arity).then_some((idx, strict_lt, may_be_neg_one))
                })
            })
            .flatten();
        if let Some((len_idx, strict_lt, may_be_neg_one)) = bound_spec
            && let Some(arg) = args.get(len_idx)
        {
            let arg_ref = eval_index_expr(arg, state, defines, contracts);
            if arg_ref.lo.is_some_and(|lo| lo >= 0)
                && let Some(bound) = arg_ref.hi
            {
                let hi = if strict_lt {
                    bound.checked_sub(1)
                } else {
                    Some(bound)
                };
                let lo = if may_be_neg_one { -1 } else { 0 };
                if let Some(hi) = hi
                    && hi >= lo
                {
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
            if events::outermost_first(&slice[consumed + 1..]).is_empty()
                && let Some(rhs) = eval_const_expr(&slice[consumed + 1..], defines)
            {
                if op == "-"
                    && let Some(res) = val.checked_sub(rhs).filter(|res| *res >= 0)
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
        let unsigned = |t: &Token| {
            t.text.starts_with(|c: char| c.is_ascii_digit())
                && t.text.to_ascii_lowercase().contains('u')
        };
        // A negative result of unsigned constants is a large value.
        return if c < 0 && slice.iter().any(unsigned) {
            IndexRefinement::non_negative()
        } else {
            IndexRefinement::exact(c)
        };
    }

    // Single variable / member / dereference / subscript path (`x`, `v->via.str.size`,
    // `*src`, `src[i]`) or `x++` / `++x` / `x--` / `--x`.
    if let Some(key) = extract_path_key(slice) {
        let mut r = state.known(&key);
        if r.lo.is_none()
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
        if let Some(elem_base) = state.element_range(ptr_name) {
            return elem_base;
        }
    }
    if slice.len() >= 4
        && is_ident(&slice[0].text)
        && slice[1].text == "["
        && matching(slice, 1, "[", "]") == Some(slice.len() - 1)
        && let Some(elem_base) = state.element_range(&slice[0].text)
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
        let base = state.known(name);
        return if slice[0].text == "+" {
            state.computed(base.add_const(1), slice)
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
        let base = state.known(name);
        return if slice[0].text == "-" {
            state.computed(base.add_const(-1), slice)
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
            then_state.apply_effects(cond, contracts);
            let mut else_state = then_state.clone();
            narrow_state_by_condition(cond, true, &mut then_state, defines, contracts);
            narrow_state_by_condition(cond, false, &mut else_state, defines, contracts);
            let a = eval_index_expr(&slice[q + 1..c], &then_state, defines, contracts);
            let b = eval_index_expr(&slice[c + 1..], &else_state, defines, contracts);
            return a.join(&b);
        }
    }

    // A comparison, `!`, `&&` and `||` are 0 or 1 (C11 §6.5.3.3, §6.5.8, §6.5.9,
    // §6.5.13, §6.5.14), e.g. `mon_lengths[isleap(year)]`.
    if events::is_truth_value(slice, state) {
        return IndexRefinement::range(0, 1);
    }

    // Top-level binary operators, the loosest first: C11 §6.5.5 to §6.5.15.
    // 1. Bitwise `&`, then the shifts: `7 & x % 4` is `7 & (x % 4)`, and
    //    `x >> 2 + 1` is `x >> 3`.
    if let Some((idx, operator)) = events::outermost_mask_or_shift(slice) {
        let (lhs, rhs) = (&slice[..idx], &slice[idx + operator.len()..]);
        match operator {
            "&" => {
                for operand in [rhs, lhs] {
                    if let Some(mask) = eval_bound_const(operand, state, defines, contracts)
                        && mask >= 0
                    {
                        let other = if std::ptr::eq(operand, rhs) { lhs } else { rhs };
                        let other = eval_index_expr(other, state, defines, contracts);
                        // The bits kept of a nonnegative value are no more
                        // than the value.
                        let hi = other
                            .hi
                            .filter(|_| other.lo.is_some_and(|lo| lo >= 0))
                            .map_or(mask, |hi| hi.min(mask));
                        return IndexRefinement::range(0, hi);
                    }
                }
            }
            ">>" => {
                if let Some(shift) = eval_bound_const(rhs, state, defines, contracts)
                    && let Some(shift) = u32::try_from(shift).ok().filter(|shift| *shift < 64)
                {
                    let value = eval_index_expr(lhs, state, defines, contracts);
                    if let Some(lo) = value.lo.filter(|lo| *lo >= 0) {
                        return IndexRefinement {
                            lo: Some(lo >> shift),
                            hi: value.hi.map(|hi| hi >> shift),
                            symbolic_lt: Vec::new(),
                        };
                    }
                }
            }
            _ => {}
        }
        return IndexRefinement::top();
    }
    // 2. Additive (`+`, `-`), so `i * 2 + 1` splits as `(i * 2) + 1`.
    //    C groups from the left: the last operator is the outermost.
    let sums = if events::is_looser_than_a_mask(slice) {
        Vec::new()
    } else {
        events::outermost_first(slice)
    };
    for &idx in &sums {
        {
            match slice[idx].text.as_str() {
                "+" if slice.get(idx + 1).is_none_or(|t| t.text != "+")
                    && slice
                        .get(idx.saturating_sub(1))
                        .is_none_or(|t| t.text != "+") =>
                {
                    if let Some(k) = eval_const_expr(&slice[idx + 1..], defines) {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        return state.computed(lhs.add_const(k), slice);
                    }
                    // Card ARRAY-INDEX-RANGE-PRECISION: `k + expr` (e.g. `8 + i`)
                    // at the outermost additive operator (Lean `const_plus_index_sound`).
                    if sums.first() == Some(&idx)
                        && let Some(k) = eval_const_expr(&slice[..idx], defines)
                    {
                        let rhs = eval_index_expr(&slice[idx + 1..], state, defines, contracts);
                        return state.computed(rhs.add_const(k), slice);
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
                            // The difference is a `ptrdiff_t` (C11 §6.5.6p9).
                            return IndexRefinement::range(0, i128::from(i64::MAX));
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
                            // Lean `ptr_within_remaining_nonneg`: `[0, len]`.
                            return IndexRefinement {
                                hi: state.known(len_var).hi,
                                ..IndexRefinement::non_negative()
                            };
                        }
                    }
                    if let Some(k) = eval_const_expr(&slice[idx + 1..], defines) {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        return state.computed(lhs.add_const(-k), slice);
                    }
                }
                _ => {}
            }
        }
    }

    // `|`, `^` and a sum that is not constant bind looser than what follows.
    if events::is_loose_operation(slice) {
        return IndexRefinement::top();
    }
    // 3. Modulo `%` and positive-constant multiplication `*`.
    for idx in events::outermost_first(slice) {
        {
            match slice[idx].text.as_str() {
                "/" => return IndexRefinement::top(),
                "%" => {
                    if let Some(modulus) =
                        eval_bound_const(&slice[idx + 1..], state, defines, contracts)
                        && modulus > 0
                    {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        if lhs.lo.is_some_and(|lo| lo >= 0) {
                            let hi = lhs.hi.map_or(modulus - 1, |hi| hi.min(modulus - 1));
                            return IndexRefinement::range(0, hi);
                        }
                    }
                    return IndexRefinement::top();
                }
                "*" => {
                    if let Some(k) = eval_const_expr(&slice[idx + 1..], defines)
                        && k > 0
                    {
                        let lhs = eval_index_expr(&slice[..idx], state, defines, contracts);
                        let scaled = IndexRefinement {
                            lo: lhs.lo.and_then(|l| l.checked_mul(k)),
                            hi: lhs.hi.and_then(|h| h.checked_mul(k)),
                            symbolic_lt: Vec::new(),
                        };
                        return state.computed(scaled, slice);
                    }
                    if let Some(k) = eval_const_expr(&slice[..idx], defines)
                        && k > 0
                    {
                        let rhs = eval_index_expr(&slice[idx + 1..], state, defines, contracts);
                        let scaled = IndexRefinement {
                            lo: rhs.lo.and_then(|l| l.checked_mul(k)),
                            hi: rhs.hi.and_then(|h| h.checked_mul(k)),
                            symbolic_lt: Vec::new(),
                        };
                        return state.computed(scaled, slice);
                    }
                    return IndexRefinement::top();
                }
                _ => {}
            }
        }
    }

    IndexRefinement::top()
}

/// Strip outer parentheses and leading casts to a pointer type. A cast to an
/// integer type may change the value, and stays.
fn strip_parens_and_pointer_casts(slice: &[Token]) -> &[Token] {
    crate::composable_syntax::strip_parens_and_pointer_casts_in(
        slice,
        |t| t.text.as_str(),
        crate::composable_syntax::SyntaxBudget::default(),
    )
    .unwrap_or(slice)
}

/// Unwrap either a direct call expression or every association arm of a C11
/// `_Generic(controlling, type1: expr1, ..., default: exprN)` expression
/// (as emitted by glibc's C23 `QChar` `strchr`/`strrchr`/`strstr` macros).
fn unwrap_call_or_generic_arms(rhs: &[Token]) -> Vec<&[Token]> {
    let slice = strip_parens_and_pointer_casts(rhs);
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
                out.push(strip_parens_and_pointer_casts(&assoc[c + 1..]));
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
            if events::outermost_first(&slice[consumed + 1..]).is_empty()
                && let Some(rhs) = eval_const_expr(&slice[consumed + 1..], defines)
            {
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
    // `A && B || C` is true without `A`: `||` binds looser.
    if truth && has_top_level_pair(slice, "|") {
        state.apply_effects(slice, contracts);
        return;
    }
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

    if matches!(
        events::before_operand(slice, state, contracts),
        events::Operand::Opaque
    ) {
        return;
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
                // A shift, or the second half of one, compares nothing.
                (angle @ ("<" | ">"), next)
                    if next == Some(angle) || slice[i - 1].text == angle =>
                {
                    continue;
                }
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
            if let Some((lhs_key, cast_ty)) = extract_cast_path_key(lhs, state) {
                if cast_ty.is_none() && eff_op == "!=" && lhs.len() == 1 && is_null_literal(rhs) {
                    state.non_null_ptrs.insert(lhs[0].text.clone());
                }
                let rhs_ref = eval_index_expr(rhs, state, defines, contracts);
                let rhs_type = comparison_type(rhs, state, defines);
                let eff_type = effective_cast_comparison_type(cast_ty, rhs_type);
                state.narrow_key(&lhs_key, eff_op, &rhs_ref, eff_type);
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
                let rhs_type = comparison_type(rhs, state, defines);
                state.narrow_shifted_key(&base_key, eff_op, shift, &rhs_ref, rhs_type);
            } else if narrow_sum_comparison(lhs, eff_op, rhs, state, defines, contracts) {
                // Handled by `narrow_sum_comparison`.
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
            } else if let Some((rhs_key, cast_ty)) = extract_cast_path_key(rhs, state) {
                if cast_ty.is_none() && eff_op == "!=" && rhs.len() == 1 && is_null_literal(lhs) {
                    state.non_null_ptrs.insert(rhs[0].text.clone());
                }
                let lhs_ref = eval_index_expr(lhs, state, defines, contracts);
                let lhs_type = comparison_type(lhs, state, defines);
                let eff_type = effective_cast_comparison_type(cast_ty, lhs_type);
                let flipped = match eff_op {
                    "<" => ">",
                    "<=" => ">=",
                    ">" => "<",
                    ">=" => "<=",
                    same => same,
                };
                state.narrow_key(&rhs_key, flipped, &lhs_ref, eff_type);
            } else {
                let flipped = match eff_op {
                    "<" => ">",
                    "<=" => ">=",
                    ">" => "<",
                    ">=" => "<=",
                    same => same,
                };
                let _ = narrow_sum_comparison(rhs, flipped, lhs, state, defines, contracts);
            }
            events::after_operand(slice, state, contracts);
            return;
        }
    }
}

/// Extract a path key from a comparison operand, optionally through a single
/// leading integer cast `(T) x` that either embeds every value of `x`'s type
/// or changes only negative values into an unsigned type of at least 32 bits
/// (C11 §6.3.1.8, card `FIXED-ARRAY-WRITE-BOUND-SHAPES`).
///
/// Fails closed (`None`) on narrowing casts, unknown source types, or sub-32-bit
/// unsigned casts.
fn extract_cast_path_key(tokens: &[Token], state: &FlowState) -> Option<(String, Option<IntType>)> {
    let slice = strip_outer_parens(tokens);
    if let Some(key) = extract_path_key(slice) {
        return Some((key, None));
    }
    if slice.first().is_some_and(|t| t.text == "(")
        && let Some(close) = matching(slice, 0, "(", ")")
        && close + 1 < slice.len()
    {
        let cast_tokens: Vec<&str> = slice[1..close].iter().map(|t| t.text.as_str()).collect();
        let cast_ty = IntType::of_words(&cast_tokens)?;
        let key = extract_path_key(&slice[close + 1..])?;
        let from_ty = state.key_type(&key)?;
        if from_ty.embeds(cast_ty)
            || (from_ty.changes_only_negatives(cast_ty) && cast_ty.min_bits >= 32)
        {
            return Some((key, Some(cast_ty)));
        }
    }
    None
}

/// Effective comparison type when the compared operand carried a sound cast
/// `(cast_ty) x`.
fn effective_cast_comparison_type(
    cast_ty: Option<IntType>,
    other_type: Option<IntType>,
) -> Option<IntType> {
    match cast_ty {
        None => other_type,
        Some(ty) if ty.is_unsigned() => Some(ty),
        Some(ty) => other_type.or(Some(ty)),
    }
}

/// Narrow operands of a sum comparison `a + b < rhs` / `<= rhs` / `== rhs`
/// when the sum cannot wrap and the other operand is provably non-negative
/// (card `FIXED-ARRAY-WRITE-BOUND-SHAPES`).
///
/// Only narrows upper bounds of `a` and/or `b`; never infers `a >= 0` or
/// `b >= 0` from an unsigned comparison on `a + b`.
fn narrow_sum_comparison(
    sum_expr: &[Token],
    eff_op: &str,
    bound_expr: &[Token],
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) -> bool {
    if !matches!(eff_op, "<" | "<=" | "==") {
        return false;
    }
    let slice = strip_outer_parens(sum_expr);
    let mut depth = 0usize;
    let mut plus_pos = None;
    for (idx, tok) in slice.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "+" if depth == 0
                && idx > 0
                && idx + 1 < slice.len()
                && slice.get(idx + 1).is_none_or(|t| t.text != "+")
                && slice[idx - 1].text != "+" =>
            {
                if plus_pos.is_some() {
                    return false;
                }
                plus_pos = Some(idx);
            }
            _ => {}
        }
    }
    let Some(plus_idx) = plus_pos else {
        return false;
    };
    let a = &slice[..plus_idx];
    let b = &slice[plus_idx + 1..];
    let rhs_ref = eval_index_expr(bound_expr, state, defines, contracts);
    let Some(rhs_hi) = rhs_ref.hi else {
        return false;
    };
    let a_ref = eval_index_expr(a, state, defines, contracts);
    let b_ref = eval_index_expr(b, state, defines, contracts);
    let sum_ty = state.expr_type(slice);
    let rhs_type = comparison_type(bound_expr, state, defines);
    let no_wrap = match sum_ty {
        Some(ty) if ty.signed == Some(true) && ty.min_bits >= 32 => {
            if rhs_type.is_some_and(IntType::is_unsigned) {
                rhs_hi <= i128::from(i32::MAX)
            } else {
                rhs_type.is_some()
            }
        }
        Some(ty) if ty.signed == Some(false) => {
            let (_, type_max) = ty.guaranteed();
            matches!(
                (a_ref.lo, a_ref.hi, b_ref.lo, b_ref.hi),
                (Some(a_lo), Some(a_hi), Some(b_lo), Some(b_hi))
                    if a_lo >= 0
                        && b_lo >= 0
                        && a_hi.checked_add(b_hi).is_some_and(|s| s <= type_max)
            )
        }
        _ => false,
    };
    if !no_wrap {
        return false;
    }
    let upper_op = if eff_op == "<" { "<" } else { "<=" };
    let mut narrowed = false;
    if let Some(a_key) = extract_path_key(a)
        && let Some(b_lo) = b_ref.lo.filter(|&lo| lo >= 0)
        && let Some(bound) = rhs_hi.checked_sub(b_lo)
    {
        state.narrow_key(
            &a_key,
            upper_op,
            &IndexRefinement {
                lo: None,
                hi: Some(bound),
                symbolic_lt: Vec::new(),
            },
            Some(IntType::INT),
        );
        narrowed = true;
    }
    if let Some(b_key) = extract_path_key(b)
        && let Some(a_lo) = a_ref.lo.filter(|&lo| lo >= 0)
        && let Some(bound) = rhs_hi.checked_sub(a_lo)
    {
        state.narrow_key(
            &b_key,
            upper_op,
            &IndexRefinement {
                lo: None,
                hi: Some(bound),
                symbolic_lt: Vec::new(),
            },
            Some(IntType::INT),
        );
        narrowed = true;
    }
    narrowed
}

/// `op op` stands at the top level of `tokens`.
fn has_top_level_pair(tokens: &[Token], op: &str) -> bool {
    let mut depth = 0usize;
    tokens.iter().enumerate().any(|(at, tok)| {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && tok.text == op && tokens.get(at + 1).is_some_and(|t| t.text == op)
    })
}

/// The type a comparison operand has, when it decides the comparison's.
fn comparison_type(
    expr: &[Token],
    state: &FlowState,
    defines: &BTreeMap<String, i128>,
) -> Option<IntType> {
    if is_unsigned_size_expr(expr, &state.arrays, defines) {
        return Some(IntType::SIZE);
    }
    if let [name] = expr
        && let Some(value) = defines.get(&name.text)
    {
        // An integer macro's type is its literal's: `int` when it fits.
        return i32::try_from(*value).is_ok().then_some(IntType::INT);
    }
    state.expr_type(expr)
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
            let val = eval_index_expr(&decl[2..], state, defines, contracts);
            let val = state.stored(&name, &val, &decl[2..]);
            state.vars.insert(name, val);
        } else if decl.len() == 1 {
            state.vars.insert(name, base.clone());
        }
    }
    true
}

fn negate_refinement(r: &IndexRefinement) -> IndexRefinement {
    IndexRefinement {
        lo: r.hi.and_then(i128::checked_neg),
        hi: r.lo.and_then(i128::checked_neg),
        ..IndexRefinement::top()
    }
}

fn strip_outer_parens(mut slice: &[Token]) -> &[Token] {
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    slice
}

enum ArrayTarget<'a> {
    /// Exact array (or exact zero-offset pointer alias) with known declaration.
    Exact(&'a str, &'a ArrayDecl),
    /// Pointer that previously pointed into `array_name` at an unknown offset.
    Inexact(&'a str),
}

fn resolve_array_target<'a>(name: &'a str, state: &'a FlowState) -> Option<ArrayTarget<'a>> {
    if let Some(decl) = state.arrays.get(name) {
        return Some(ArrayTarget::Exact(name, decl));
    }
    let mut cur = name;
    for _ in 0..8 {
        let Some(next) = state.ptr_alias.get(cur) else {
            break;
        };
        if let Some(decl) = state.arrays.get(next) {
            return Some(ArrayTarget::Exact(next.as_str(), decl));
        }
        cur = next.as_str();
    }
    if let Some(arr_name) = state.may_alias_arrays.get(name)
        && state.arrays.contains_key(arr_name)
    {
        return Some(ArrayTarget::Inexact(arr_name.as_str()));
    }
    None
}

fn find_rhs_array_base<'a>(rhs: &'a [Token], state: &'a FlowState) -> Option<&'a str> {
    let rhs = strip_outer_parens(rhs);
    if rhs.len() == 1 && is_ident(&rhs[0].text) {
        return match resolve_array_target(&rhs[0].text, state) {
            Some(ArrayTarget::Exact(arr, _) | ArrayTarget::Inexact(arr)) => Some(arr),
            None => None,
        };
    }
    // `&a[...]`
    if rhs.len() >= 4
        && rhs[0].text == "&"
        && is_ident(&rhs[1].text)
        && rhs[2].text == "["
        && let Some(ArrayTarget::Exact(arr, _) | ArrayTarget::Inexact(arr)) =
            resolve_array_target(&rhs[1].text, state)
    {
        return Some(arr);
    }
    // `a + k` or `k + a` or `a - k`
    let mut depth = 0usize;
    for idx in 1..rhs.len().saturating_sub(1) {
        match rhs[idx].text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "+" | "-" if depth == 0 => {
                let lhs = strip_outer_parens(&rhs[..idx]);
                let tail = strip_outer_parens(&rhs[idx + 1..]);
                if lhs.len() == 1
                    && is_ident(&lhs[0].text)
                    && let Some(ArrayTarget::Exact(arr, _) | ArrayTarget::Inexact(arr)) =
                        resolve_array_target(&lhs[0].text, state)
                {
                    return Some(arr);
                }
                if rhs[idx].text == "+"
                    && tail.len() == 1
                    && is_ident(&tail[0].text)
                    && let Some(ArrayTarget::Exact(arr, _) | ArrayTarget::Inexact(arr)) =
                        resolve_array_target(&tail[0].text, state)
                {
                    return Some(arr);
                }
            }
            _ => {}
        }
    }
    None
}

/// Decode a raw C string literal token (`"..."`) into its byte-level string
/// contents up to the first NUL byte (`\0`). Returns `None` on malformed or
/// unrecognized escape sequences (fail-closed).
fn decode_c_string_literal(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' || bytes[bytes.len() - 1] != b'"' {
        return None;
    }
    let inner = &bytes[1..bytes.len() - 1];
    let mut out = String::new();
    let mut i = 0usize;
    while i < inner.len() {
        if inner[i] != b'\\' {
            if inner[i] == 0 {
                break;
            }
            out.push(inner[i] as char);
            i += 1;
            continue;
        }
        i += 1;
        if i >= inner.len() {
            return None;
        }
        match inner[i] {
            b'\\' => {
                out.push('\\');
                i += 1;
            }
            b'"' => {
                out.push('"');
                i += 1;
            }
            b'\'' => {
                out.push('\'');
                i += 1;
            }
            b'?' => {
                out.push('?');
                i += 1;
            }
            b'a' => {
                out.push('\x07');
                i += 1;
            }
            b'b' => {
                out.push('\x08');
                i += 1;
            }
            b'f' => {
                out.push('\x0c');
                i += 1;
            }
            b'n' => {
                out.push('\n');
                i += 1;
            }
            b'r' => {
                out.push('\r');
                i += 1;
            }
            b't' => {
                out.push('\t');
                i += 1;
            }
            b'v' => {
                out.push('\x0b');
                i += 1;
            }
            b'0'..=b'7' => {
                let mut val = 0u32;
                let mut digits = 0usize;
                while i < inner.len() && digits < 3 && (b'0'..=b'7').contains(&inner[i]) {
                    val = val * 8 + u32::from(inner[i] - b'0');
                    i += 1;
                    digits += 1;
                }
                if val == 0 {
                    break;
                }
                out.push(char::from_u32(val & 0xFF).unwrap_or('?'));
            }
            b'x' => {
                i += 1;
                let mut val = 0u32;
                let mut digits = 0usize;
                while i < inner.len() && inner[i].is_ascii_hexdigit() {
                    let d = match inner[i] {
                        b'0'..=b'9' => u32::from(inner[i] - b'0'),
                        b'a'..=b'f' => u32::from(inner[i] - b'a') + 10,
                        b'A'..=b'F' => u32::from(inner[i] - b'A') + 10,
                        _ => unreachable!(),
                    };
                    val = (val << 4) | d;
                    i += 1;
                    digits += 1;
                }
                if digits == 0 {
                    return None;
                }
                if (val & 0xFF) == 0 {
                    break;
                }
                out.push(char::from_u32(val & 0xFF).unwrap_or('?'));
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Extract decoded C string literals from `source` aligned with the
/// `__qcore_literal__` tokens in `tokens`, keyed by absolute token index.
/// Lines whose literal count disagrees with `tokens` are dropped fail-closed.
fn extract_token_string_literals(source: &str, tokens: &[Token]) -> BTreeMap<usize, String> {
    let bytes = source.as_bytes();
    let splice = |at: usize| -> Option<usize> {
        if bytes.get(at) != Some(&b'\\') {
            return None;
        }
        match (bytes.get(at + 1), bytes.get(at + 2)) {
            (Some(&b'\n'), _) => Some(2),
            (Some(&b'\r'), Some(&b'\n')) => Some(3),
            _ => None,
        }
    };
    let mut per_line: BTreeMap<usize, Vec<Option<String>>> = BTreeMap::new();
    let (mut at, mut line, mut line_start) = (0usize, 1usize, true);
    while at < bytes.len() {
        if let Some(width) = splice(at) {
            line += 1;
            at += width;
            continue;
        }
        let byte = bytes[at];
        let next = bytes.get(at + 1);
        match byte {
            b'\n' => {
                line += 1;
                line_start = true;
                at += 1;
            }
            b'/' if next == Some(&b'*') => {
                line_start = false;
                at += 2;
                while at + 1 < bytes.len() && !(bytes[at] == b'*' && bytes[at + 1] == b'/') {
                    line += usize::from(bytes[at] == b'\n');
                    at += 1;
                }
                at = (at + 2).min(bytes.len());
            }
            b'/' | b'#'
                if (byte == b'#' && line_start) || (byte == b'/' && next == Some(&b'/')) =>
            {
                while at < bytes.len() && bytes[at] != b'\n' {
                    let width = splice(at);
                    line += usize::from(width.is_some());
                    at += width.unwrap_or(1);
                }
            }
            b'"' | b'\'' => {
                line_start = false;
                let (start, first_line) = (at, line);
                at += 1;
                while at < bytes.len() && bytes[at] != byte {
                    line += usize::from(bytes[at] == b'\n');
                    if bytes[at] == b'\\' {
                        at += 2;
                    } else {
                        at += 1;
                    }
                }
                if at < bytes.len() {
                    at += 1;
                }
                let decoded = if byte == b'"' {
                    source.get(start..at).and_then(decode_c_string_literal)
                } else {
                    None
                };
                per_line.entry(first_line).or_default().push(decoded);
            }
            _ => {
                line_start &= byte.is_ascii_whitespace();
                at += 1;
            }
        }
    }
    let mut tok_indices_by_line: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.text == "__qcore_literal__" {
            tok_indices_by_line.entry(tok.line).or_default().push(idx);
        }
    }
    let mut out = BTreeMap::new();
    for (line_no, indices) in tok_indices_by_line {
        if let Some(decoded_list) = per_line.get(&line_no)
            && decoded_list.len() == indices.len()
        {
            for (tok_idx, decoded) in indices.into_iter().zip(decoded_list.iter()) {
                if let Some(s) = decoded {
                    out.insert(tok_idx, s.clone());
                }
            }
        }
    }
    out
}

/// Compute a sound lower bound on the C99 §7.21.6.5 would-be formatted byte
/// length of `fmt` given known string-literal arguments `str_args` (indexed by
/// 0-based variadic argument position).
///
/// Returns `None` on malformed or unmodeled format specifiers (fail-closed).
fn printf_min_would_be_len(fmt: &str, str_args: &[Option<&str>]) -> Option<i128> {
    let bytes = fmt.as_bytes();
    let mut i = 0usize;
    let mut arg_idx = 0usize;
    let mut total: i128 = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            total += 1;
            i += 1;
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            return None;
        }
        if bytes[i] == b'%' {
            total += 1;
            i += 1;
            continue;
        }
        // Flags: '-', '+', ' ', '#', '0'.
        while i < bytes.len() && matches!(bytes[i], b'-' | b'+' | b' ' | b'#' | b'0') {
            i += 1;
        }
        // Minimum field width (dynamic '*' is unmodeled -> fail-closed).
        let mut width: i128 = 0;
        if i < bytes.len() && bytes[i] == b'*' {
            return None;
        }
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            width = width
                .checked_mul(10)?
                .checked_add(i128::from(bytes[i] - b'0'))?;
            i += 1;
        }
        // Optional precision (dynamic '.*' is unmodeled -> fail-closed).
        let mut precision: Option<i128> = None;
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            if i < bytes.len() && bytes[i] == b'*' {
                return None;
            }
            let mut p: i128 = 0;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                p = p
                    .checked_mul(10)?
                    .checked_add(i128::from(bytes[i] - b'0'))?;
                i += 1;
            }
            precision = Some(p);
        }
        // Optional length modifiers.
        if i < bytes.len() {
            match bytes[i] {
                b'h' => {
                    i += 1;
                    if i < bytes.len() && bytes[i] == b'h' {
                        i += 1;
                    }
                }
                b'l' => {
                    i += 1;
                    if i < bytes.len() && bytes[i] == b'l' {
                        i += 1;
                    }
                }
                b'j' | b'z' | b't' | b'L' => {
                    i += 1;
                }
                _ => {}
            }
        }
        if i >= bytes.len() {
            return None;
        }
        let spec = bytes[i];
        i += 1;
        match spec {
            b's' => {
                let s_min = match str_args.get(arg_idx).copied().flatten() {
                    Some(s) => {
                        let slen = i128::try_from(s.len()).ok()?;
                        match precision {
                            Some(p) => slen.min(p),
                            None => slen,
                        }
                    }
                    None => 0,
                };
                total = total.checked_add(width.max(s_min))?;
                arg_idx += 1;
            }
            b'd' | b'i' | b'u' | b'o' | b'x' | b'X' => {
                let min_digits = precision.unwrap_or(1);
                total = total.checked_add(width.max(min_digits))?;
                arg_idx += 1;
            }
            b'c' | b'f' | b'F' | b'e' | b'E' | b'g' | b'G' | b'a' | b'A' | b'p' => {
                total = total.checked_add(width.max(1))?;
                arg_idx += 1;
            }
            _ => return None,
        }
    }
    if total > i128::from(i32::MAX) {
        return None;
    }
    Some(total)
}

/// Extract parameter names (in declaration order) and whether the parameter
/// list ends with `...` (variadic).
fn parse_func_param_names(params: &[Token]) -> (Vec<String>, bool) {
    let mut names = Vec::new();
    let mut variadic = false;
    for param in split_call_args(params) {
        if param.is_empty() || (param.len() == 1 && param[0].text == "void") {
            continue;
        }
        if param.iter().any(|t| t.text == ".") {
            variadic = true;
            continue;
        }
        // Strip trailing array brackets `char buf[N]`.
        let mut end = param.len();
        while end >= 2 && param[end - 1].text == "]" {
            if let Some(open) = param[..end].iter().rposition(|t| t.text == "[") {
                end = open;
            } else {
                break;
            }
        }
        if end >= 1 && is_ident(&param[end - 1].text) {
            names.push(param[end - 1].text.clone());
        } else {
            names.push(String::new());
        }
    }
    (names, variadic)
}

/// Resolve an argument slice that consists purely of one or more adjacent
/// C string literals (`"a"` or `"a" "b"`) using `state.token_string_literals`.
fn resolve_arg_string_literal(arg: &[Token], arg_base: usize, state: &FlowState) -> Option<String> {
    let mut slice = arg;
    let mut offset = 0usize;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
        offset += 1;
    }
    if slice.is_empty() || !slice.iter().all(|t| t.text == "__qcore_literal__") {
        return None;
    }
    let mut out = String::new();
    for k in 0..slice.len() {
        let s = state.token_string_literals.get(&(arg_base + offset + k))?;
        out.push_str(s);
    }
    Some(out)
}

/// Split call arguments inside `tokens[open_paren + 1 .. close_paren]`,
/// returning `(arg_slice, start_offset_relative_to_tokens)`.
fn split_call_args_with_offsets(
    tokens: &[Token],
    open_paren: usize,
    close_paren: usize,
) -> Vec<(&[Token], usize)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = open_paren + 1;
    for i in open_paren + 1..close_paren {
        match tokens[i].text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                out.push((&tokens[start..i], start));
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < close_paren {
        out.push((&tokens[start..close_paren], start));
    }
    out
}

/// Return `true` iff `cond` solely constrains variables in `state.snprintf_rets`
/// against integer constants (e.g. `ret >= 0`, `ret < 0`, `ret == -1`,
/// `ret >= 0 && ret < 256`). Any other condition (such as `!ctx->log_cb`,
/// `ctx->log_cb == NULL`, `level <= ctx->log_level`, `flag`) is treated as an
/// unproved external reachability guard.
fn is_pure_snprintf_ret_guard(cond: &[Token], state: &FlowState) -> bool {
    let slice = strip_outer_parens(cond);
    if slice.is_empty() {
        return false;
    }
    // Split on top-level `&&` or `||`.
    let mut depth = 0usize;
    for i in 0..slice.len().saturating_sub(1) {
        match slice[i].text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "&" if depth == 0 && slice[i + 1].text == "&" => {
                return is_pure_snprintf_ret_guard(&slice[..i], state)
                    && is_pure_snprintf_ret_guard(&slice[i + 2..], state);
            }
            "|" if depth == 0 && slice[i + 1].text == "|" => {
                return is_pure_snprintf_ret_guard(&slice[..i], state)
                    && is_pure_snprintf_ret_guard(&slice[i + 2..], state);
            }
            _ => {}
        }
    }
    if slice[0].text == "!" {
        return is_pure_snprintf_ret_guard(&slice[1..], state);
    }
    // Single comparison `var OP const` or `const OP var`.
    let mut depth = 0usize;
    for i in 0..slice.len() {
        match slice[i].text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "<" | ">" | "=" | "!" if depth == 0 => {
                let op_end = if slice.get(i + 1).is_some_and(|t| t.text == "=") {
                    i + 2
                } else if matches!(slice[i].text.as_str(), "<" | ">") {
                    i + 1
                } else {
                    continue;
                };
                let lhs = strip_outer_parens(&slice[..i]);
                let rhs = strip_outer_parens(&slice[op_end..]);
                let lhs_is_ret = lhs.len() == 1 && state.snprintf_rets.contains_key(&lhs[0].text);
                let rhs_is_ret = rhs.len() == 1 && state.snprintf_rets.contains_key(&rhs[0].text);
                let lhs_is_const = !lhs.is_empty()
                    && lhs.iter().all(|t| {
                        t.text.chars().all(|c| c.is_ascii_digit())
                            || matches!(t.text.as_str(), "-" | "+" | "(" | ")" | "sizeof")
                            || state.arrays.contains_key(&t.text)
                    });
                let rhs_is_const = !rhs.is_empty()
                    && rhs.iter().all(|t| {
                        t.text.chars().all(|c| c.is_ascii_digit())
                            || matches!(t.text.as_str(), "-" | "+" | "(" | ")" | "sizeof")
                            || state.arrays.contains_key(&t.text)
                    });
                return (lhs_is_ret && rhs_is_const) || (rhs_is_ret && lhs_is_const);
            }
            _ => {}
        }
    }
    false
}

/// Compute a proved lower bound on the C99 would-be output length of a
/// `snprintf(buf, cap, fmt, ...)` or `vsnprintf(buf, cap, fmt, ap)` call
/// appearing as `rhs` (with unit token offset `rhs_base`).
fn compute_snprintf_origin(
    rhs: &[Token],
    rhs_base: Option<usize>,
    function: &str,
    state: &FlowState,
) -> Option<SnprintfRetOrigin> {
    let mut slice = rhs;
    let mut offset = 0usize;
    while slice.len() >= 2
        && slice[0].text == "("
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
        offset += 1;
    }
    if slice.len() < 3
        || !is_ident(&slice[0].text)
        || slice[1].text != "("
        || matching(slice, 1, "(", ")") != Some(slice.len() - 1)
    {
        return None;
    }
    let callee = slice[0].text.as_str();
    if !matches!(callee, "snprintf" | "vsnprintf") || state.facts.is_defined_function(callee) {
        return None;
    }
    let args = split_call_args_with_offsets(slice, 1, slice.len() - 1);
    if args.len() < 3 {
        return None;
    }
    let (fmt_arg, fmt_rel) = args[2];
    let mut best_min_len: Option<i128> = None;
    let mut update_best = |cand: Option<i128>| {
        if let Some(c) = cand {
            best_min_len = Some(best_min_len.map_or(c, |prev| prev.max(c)));
        }
    };

    // Case 1: direct string-literal format in `snprintf`/`vsnprintf`.
    if let Some(base) = rhs_base
        && let Some(fmt_str) = resolve_arg_string_literal(fmt_arg, base + offset + fmt_rel, state)
    {
        if callee == "vsnprintf" {
            // `vsnprintf(buf, cap, "<literal>", ap)`: lower bound from literal
            // format string alone (variadic args unknown).
            update_best(printf_min_would_be_len(&fmt_str, &[]));
        } else {
            // `snprintf(buf, cap, "<fmt>", arg0, arg1, ...)`: resolve literal
            // arguments directly, and also substitute intra-unit caller
            // string-literal arguments when an argument is a function parameter.
            let var_args = &args[3..];
            let direct_strs: Vec<Option<String>> = var_args
                .iter()
                .map(|&(a, rel)| resolve_arg_string_literal(a, base + offset + rel, state))
                .collect();
            let direct_refs: Vec<Option<&str>> = direct_strs.iter().map(|s| s.as_deref()).collect();
            update_best(printf_min_would_be_len(&fmt_str, &direct_refs));

            if let Some(calls) = state.caller_str_args.get(function) {
                for caller_args in calls {
                    let sub_strs: Vec<Option<&str>> = var_args
                        .iter()
                        .enumerate()
                        .map(|(k, &(a, _))| {
                            if let Some(s) = direct_strs[k].as_deref() {
                                return Some(s);
                            }
                            let a_stripped = strip_outer_parens(a);
                            if a_stripped.len() == 1
                                && is_ident(&a_stripped[0].text)
                                && let Some(pi) = state
                                    .param_names
                                    .iter()
                                    .position(|p| p == &a_stripped[0].text)
                            {
                                return caller_args.get(pi).and_then(|s| s.as_deref());
                            }
                            None
                        })
                        .collect();
                    update_best(printf_min_would_be_len(&fmt_str, &sub_strs));
                }
            }
        }
    } else {
        // Case 2: format argument is a parameter `fmt` of `function`; check
        // reachable intra-unit callers passing a literal format string (and
        // variadic string-literal arguments for `vsnprintf` wrappers).
        let fmt_stripped = strip_outer_parens(fmt_arg);
        if fmt_stripped.len() == 1
            && is_ident(&fmt_stripped[0].text)
            && let Some(fmt_pi) = state
                .param_names
                .iter()
                .position(|p| p == &fmt_stripped[0].text)
            && let Some(calls) = state.caller_str_args.get(function)
        {
            for caller_args in calls {
                if let Some(Some(caller_fmt)) = caller_args.get(fmt_pi) {
                    if callee == "vsnprintf" && state.is_variadic {
                        let tail: Vec<Option<&str>> = caller_args
                            .get(fmt_pi + 1..)
                            .unwrap_or(&[])
                            .iter()
                            .map(|s| s.as_deref())
                            .collect();
                        update_best(printf_min_would_be_len(caller_fmt, &tail));
                    } else if callee == "snprintf" {
                        let var_args = &args[3..];
                        let sub_strs: Vec<Option<String>> = var_args
                            .iter()
                            .map(|&(a, rel)| {
                                if let Some(base) = rhs_base
                                    && let Some(s) =
                                        resolve_arg_string_literal(a, base + offset + rel, state)
                                {
                                    return Some(s);
                                }
                                let a_stripped = strip_outer_parens(a);
                                if a_stripped.len() == 1
                                    && is_ident(&a_stripped[0].text)
                                    && let Some(pi) = state
                                        .param_names
                                        .iter()
                                        .position(|p| p == &a_stripped[0].text)
                                {
                                    return caller_args.get(pi).and_then(|s| s.clone());
                                }
                                None
                            })
                            .collect();
                        let sub_refs: Vec<Option<&str>> =
                            sub_strs.iter().map(|s| s.as_deref()).collect();
                        update_best(printf_min_would_be_len(caller_fmt, &sub_refs));
                    }
                }
            }
        }
    }

    Some(SnprintfRetOrigin {
        min_would_be_len: best_min_len,
        reachable_without_unproved_guard: !state.gated_by_unproved_guard,
    })
}

/// If `idx_tokens` (after stripping outer parens) is a single identifier tracked
/// in `state.snprintf_rets`, return its origin.
fn snprintf_origin_of_index<'a>(
    idx_tokens: &[Token],
    state: &'a FlowState,
) -> Option<&'a SnprintfRetOrigin> {
    let stripped = strip_outer_parens(idx_tokens);
    if stripped.len() == 1 && is_ident(&stripped[0].text) {
        state.snprintf_rets.get(&stripped[0].text)
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn record_array_access(
    unit_path: &str,
    function: &str,
    line: usize,
    array: &str,
    extent: Option<u64>,
    is_pure_addr_of: bool,
    idx_ref: &IndexRefinement,
    snprintf_origin: Option<&SnprintfRetOrigin>,
    gated_by_unproved_guard: bool,
    report: &mut ArrayBoundsReport,
) {
    let mut snprintf_witness_len: Option<i128> = None;
    let (verdict, reported_extent) = match extent {
        Some(ext) => {
            let effective_extent = if is_pure_addr_of {
                ext.saturating_add(1)
            } else {
                ext
            };
            let v = if let (Some(lo), Some(hi)) = (idx_ref.lo, idx_ref.hi)
                && lo > hi
            {
                // Empty/contradictory refinement from an unmodeled branch -> fail-closed Unknown.
                RefinementVerdict::Unknown
            } else if let Some(origin) = snprintf_origin {
                let base_v = idx_ref.check_bounds(&ArrayExtent::Const(effective_extent));
                let pre = SnprintfOverrunPrecondition {
                    reachable_without_unproved_guard: origin.reachable_without_unproved_guard
                        && !gated_by_unproved_guard,
                    min_would_be_len: origin.min_would_be_len,
                };
                let classified = idx_ref.classify_snprintf_write(effective_extent, &pre);
                if classified == RefinementVerdict::Unsafe && base_v != RefinementVerdict::Unsafe {
                    snprintf_witness_len = origin.min_would_be_len;
                }
                classified
            } else {
                idx_ref.check_bounds(&ArrayExtent::Const(effective_extent))
            };
            (v, ext)
        }
        None => (RefinementVerdict::Unknown, 0),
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
                line,
                array: array.to_owned(),
                extent: reported_extent,
                verdict,
                index_summary: format_refinement(idx_ref),
                reason: format!(
                    "index into `{array}[{reported_extent}]` unproved ({})",
                    format_refinement(idx_ref)
                ),
            });
        }
        RefinementVerdict::Unsafe => {
            report.unsafe_accesses += 1;
            let reason = if let Some(min_len) = snprintf_witness_len {
                format!(
                    "out-of-bounds snprintf/vsnprintf return into `{array}[{reported_extent}]` (would-be length >= {min_len}, {})",
                    format_refinement(idx_ref)
                )
            } else {
                format!(
                    "out-of-bounds index into `{array}[{reported_extent}]` ({})",
                    format_refinement(idx_ref)
                )
            };
            report.diagnostics.push(ArrayBoundsDiagnostic {
                unit_path: unit_path.to_owned(),
                function: function.to_owned(),
                line,
                array: array.to_owned(),
                extent: reported_extent,
                verdict,
                index_summary: format_refinement(idx_ref),
                reason,
            });
        }
    }
}

fn is_unary_star_at(tokens: &[Token], i: usize) -> bool {
    i == 0
        || matches!(
            tokens[i - 1].text.as_str(),
            "=" | "("
                | "["
                | "{"
                | ","
                | ";"
                | "?"
                | ":"
                | "+"
                | "-"
                | "*"
                | "/"
                | "%"
                | "&"
                | "|"
                | "^"
                | "!"
                | "~"
                | "<"
                | ">"
                | "return"
                | "case"
        )
        || (tokens[i - 1].text == ")" && events::closes_cast(tokens, i - 1))
}

/// Check every `arr[idx]` subscript, `a[i][j]` multi-dimensional subscript,
/// `p[idx]` alias subscript, and `*(a + idx)` pointer-arithmetic dereference
/// inside `tokens` where the target array has a known declared extent in
/// `state.arrays`. Respects C11 §6.5.13/§6.5.14 short-circuit evaluation for
/// top-level `A && B` (narrowing `B` by `A == true`) and `A || B` (narrowing
/// `B` by `A == false`).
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
    let slice = strip_outer_parens(tokens);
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
                    events::before_right_operand(rhs, &mut rhs_state, contracts);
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
        // Card ARRAY-ACCESS-SHAPES-NOT-INVENTORIED: `*(a + i)`, `*(i + a)`,
        // `*(a - i)`, `*(p + i)` when `p = a`, `*(a[0] + i)`, `*(a)`.
        if tokens[i].text == "*"
            && is_unary_star_at(tokens, i)
            && tokens.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close) = matching(tokens, i + 1, "(", ")")
        {
            let inner = strip_outer_parens(&tokens[i + 2..close]);
            let is_pure_addr_of = i >= 1
                && tokens[i - 1].text == "&"
                && !(i >= 2 && tokens[i - 2].text == "&")
                && !tokens.get(close + 1).is_some_and(|t| {
                    matches!(t.text.as_str(), "." | "[")
                        || (t.text == "-" && tokens.get(close + 2).is_some_and(|t2| t2.text == ">"))
                });
            let mut matched_deref = false;
            // `*(a)` -> exact index 0 into `a`
            if inner.len() == 1
                && is_ident(&inner[0].text)
                && let Some(target) = resolve_array_target(&inner[0].text, state)
            {
                let (arr_name, ext) = match target {
                    ArrayTarget::Exact(name, decl) => (name, Some(decl.extent)),
                    ArrayTarget::Inexact(name) => (name, None),
                };
                record_array_access(
                    unit_path,
                    function,
                    tokens[i].line,
                    arr_name,
                    ext,
                    is_pure_addr_of,
                    &IndexRefinement::exact(0),
                    None,
                    state.gated_by_unproved_guard,
                    report,
                );
                matched_deref = true;
            } else {
                // Split on top-level `+` or `-` inside `*(...)`.
                let mut depth = 0usize;
                for op_idx in 1..inner.len().saturating_sub(1) {
                    match inner[op_idx].text.as_str() {
                        "(" | "[" | "{" => depth += 1,
                        ")" | "]" | "}" => depth = depth.saturating_sub(1),
                        "+" | "-" if depth == 0 => {
                            let op = inner[op_idx].text.as_str();
                            let lhs = strip_outer_parens(&inner[..op_idx]);
                            let rhs = strip_outer_parens(&inner[op_idx + 1..]);
                            if lhs.len() == 1
                                && is_ident(&lhs[0].text)
                                && let Some(target) = resolve_array_target(&lhs[0].text, state)
                            {
                                let raw_ref = eval_index_expr(rhs, state, defines, contracts);
                                let idx_ref = if op == "-" {
                                    negate_refinement(&raw_ref)
                                } else {
                                    raw_ref
                                };
                                let (arr_name, ext) = match target {
                                    ArrayTarget::Exact(name, decl) => (name, Some(decl.extent)),
                                    ArrayTarget::Inexact(name) => (name, None),
                                };
                                let snp_origin = if op == "+" {
                                    snprintf_origin_of_index(rhs, state)
                                } else {
                                    None
                                };
                                record_array_access(
                                    unit_path,
                                    function,
                                    tokens[i].line,
                                    arr_name,
                                    ext,
                                    is_pure_addr_of,
                                    &idx_ref,
                                    snp_origin,
                                    state.gated_by_unproved_guard,
                                    report,
                                );
                                check_subscripts_in_expr(
                                    rhs, unit_path, function, state, defines, contracts, report,
                                );
                                matched_deref = true;
                                break;
                            } else if op == "+"
                                && rhs.len() == 1
                                && is_ident(&rhs[0].text)
                                && let Some(target) = resolve_array_target(&rhs[0].text, state)
                            {
                                let idx_ref = eval_index_expr(lhs, state, defines, contracts);
                                let (arr_name, ext) = match target {
                                    ArrayTarget::Exact(name, decl) => (name, Some(decl.extent)),
                                    ArrayTarget::Inexact(name) => (name, None),
                                };
                                let snp_origin = snprintf_origin_of_index(lhs, state);
                                record_array_access(
                                    unit_path,
                                    function,
                                    tokens[i].line,
                                    arr_name,
                                    ext,
                                    is_pure_addr_of,
                                    &idx_ref,
                                    snp_origin,
                                    state.gated_by_unproved_guard,
                                    report,
                                );
                                check_subscripts_in_expr(
                                    lhs, unit_path, function, state, defines, contracts, report,
                                );
                                matched_deref = true;
                                break;
                            } else if lhs.len() >= 4
                                && is_ident(&lhs[0].text)
                                && lhs[1].text == "["
                                && matching(lhs, 1, "[", "]") == Some(lhs.len() - 1)
                                && let Some(ArrayTarget::Exact(arr_name, decl)) =
                                    resolve_array_target(&lhs[0].text, state)
                                && !decl.inner_extents.is_empty()
                            {
                                // `*(a[row] + col)` on 2D array `a[M][N]`: check `a[row]`
                                // and then check `col` against `inner_extents[0]`.
                                check_subscripts_in_expr(
                                    lhs, unit_path, function, state, defines, contracts, report,
                                );
                                let raw_ref = eval_index_expr(rhs, state, defines, contracts);
                                let idx_ref = if op == "-" {
                                    negate_refinement(&raw_ref)
                                } else {
                                    raw_ref
                                };
                                let snp_origin = if op == "+" {
                                    snprintf_origin_of_index(rhs, state)
                                } else {
                                    None
                                };
                                record_array_access(
                                    unit_path,
                                    function,
                                    tokens[i].line,
                                    arr_name,
                                    decl.inner_extents[0],
                                    is_pure_addr_of,
                                    &idx_ref,
                                    snp_origin,
                                    state.gated_by_unproved_guard,
                                    report,
                                );
                                check_subscripts_in_expr(
                                    rhs, unit_path, function, state, defines, contracts, report,
                                );
                                matched_deref = true;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
            if matched_deref {
                i = close + 1;
                continue;
            }
        }
        // Skip member accesses `x->arr[i]` / `x.arr[i]` (different namespace from local `arr`).
        let is_member = (i >= 2 && tokens[i - 2].text == "-" && tokens[i - 1].text == ">")
            || (i >= 1 && tokens[i - 1].text == ".");
        if !is_member
            && is_ident(&tokens[i].text)
            && tokens.get(i + 1).is_some_and(|t| t.text == "[")
            && let Some(close) = matching(tokens, i + 1, "[", "]")
            && let Some(target) = resolve_array_target(&tokens[i].text, state)
        {
            // ISO C §6.5.6p8: `&arr[N]` (one-past-the-end address without dereference
            // or further member/subscript projection) is well-defined for `0 <= idx <= N`.
            let has_addr_of_prefix =
                i >= 1 && tokens[i - 1].text == "&" && !(i >= 2 && tokens[i - 2].text == "&");
            let is_pure_addr_at = |end_brack: usize| {
                has_addr_of_prefix
                    && !tokens.get(end_brack + 1).is_some_and(|t| {
                        matches!(t.text.as_str(), "." | "[")
                            || (t.text == "-"
                                && tokens.get(end_brack + 2).is_some_and(|t2| t2.text == ">"))
                    })
            };
            let (arr_name, outer_ext, inner_extents): (&str, Option<u64>, &[Option<u64>]) =
                match target {
                    ArrayTarget::Exact(name, decl) => {
                        (name, Some(decl.extent), decl.inner_extents.as_slice())
                    }
                    ArrayTarget::Inexact(name) => (name, None, &[]),
                };
            let idx_tokens = &tokens[i + 2..close];
            let idx_ref = eval_index_expr(idx_tokens, state, defines, contracts);
            let snp_origin = snprintf_origin_of_index(idx_tokens, state);
            record_array_access(
                unit_path,
                function,
                tokens[i].line,
                arr_name,
                outer_ext,
                is_pure_addr_at(close),
                &idx_ref,
                snp_origin,
                state.gated_by_unproved_guard,
                report,
            );
            // Also check any nested subscripts inside `idx_tokens`.
            check_subscripts_in_expr(
                idx_tokens, unit_path, function, state, defines, contracts, report,
            );
            // Card ARRAY-ACCESS-SHAPES-NOT-INVENTORIED: check chained inner
            // subscripts `a[idx0][idx1]...` against `inner_extents`.
            let mut cur_close = close;
            let mut dim_idx = 0usize;
            while tokens.get(cur_close + 1).is_some_and(|t| t.text == "[")
                && let Some(next_close) = matching(tokens, cur_close + 1, "[", "]")
            {
                let inner_idx_tokens = &tokens[cur_close + 2..next_close];
                let inner_snp_origin = snprintf_origin_of_index(inner_idx_tokens, state);
                if let Some(&inner_ext) = inner_extents.get(dim_idx) {
                    let inner_idx_ref =
                        eval_index_expr(inner_idx_tokens, state, defines, contracts);
                    record_array_access(
                        unit_path,
                        function,
                        tokens[cur_close + 1].line,
                        arr_name,
                        inner_ext,
                        is_pure_addr_at(next_close),
                        &inner_idx_ref,
                        inner_snp_origin,
                        state.gated_by_unproved_guard,
                        report,
                    );
                } else if outer_ext.is_none() {
                    let inner_idx_ref =
                        eval_index_expr(inner_idx_tokens, state, defines, contracts);
                    record_array_access(
                        unit_path,
                        function,
                        tokens[cur_close + 1].line,
                        arr_name,
                        None,
                        is_pure_addr_at(next_close),
                        &inner_idx_ref,
                        inner_snp_origin,
                        state.gated_by_unproved_guard,
                        report,
                    );
                }
                check_subscripts_in_expr(
                    inner_idx_tokens,
                    unit_path,
                    function,
                    state,
                    defines,
                    contracts,
                    report,
                );
                cur_close = next_close;
                dim_idx += 1;
            }
            i = cur_close + 1;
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
    let mut inner_extents = Vec::new();
    let mut pos = rbrack + 1;
    while pos < head.len() && head[pos].text == "[" {
        let Some(next_rbrack) = matching(head, pos, "[", "]") else {
            break;
        };
        inner_extents.push(eval_const_extent(&head[pos + 1..next_rbrack], defines));
        pos = next_rbrack + 1;
    }
    let is_byte_elem = inner_extents.is_empty() && is_byte_elem_type(&type_tokens);
    let elem_refinement = base_refinement_for_type(&type_tokens);
    let init_start = (eq_or_end + 1 < stmt.len()).then_some(eq_or_end + 1);
    Some((
        name,
        ArrayDecl {
            extent,
            inner_extents,
            is_byte_elem,
            elem_refinement,
        },
        init_start,
    ))
}

#[allow(clippy::too_many_arguments)]
fn analyze_simple_stmt(
    stmt: &[Token],
    stmt_base: Option<usize>,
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
    if let Some(parts) = events::comma_parts(stmt) {
        for part in parts {
            analyze_simple_stmt(
                part, None, unit_path, function, state, defines, contracts, report,
            );
        }
        return;
    }
    if events::is_one_call(stmt, state) {
        events::read_one_call(stmt, state, contracts, |state| {
            read_simple_stmt(
                stmt, stmt_base, unit_path, function, state, defines, contracts, report,
            );
        });
        return;
    }
    let pending = events::before_statement(stmt, state, contracts);
    read_simple_stmt(
        stmt, stmt_base, unit_path, function, state, defines, contracts, report,
    );
    events::after_statement(stmt, &pending, state, contracts);
}

/// Pass-1 collector: record string-literal arguments of direct calls to
/// intra-unit functions reached without an unproved external guard.
fn collect_caller_str_args(stmt: &[Token], stmt_base: Option<usize>, state: &FlowState) {
    let Some(base) = stmt_base else {
        return;
    };
    if state.in_trial || state.gated_by_unproved_guard {
        return;
    }
    let Some(ref collector) = state.caller_str_args_collector else {
        return;
    };
    for idx in 0..stmt.len().saturating_sub(2) {
        if is_ident(&stmt[idx].text)
            && stmt[idx + 1].text == "("
            && let Some(close) = matching(stmt, idx + 1, "(", ")")
            && state.unit_func_names.contains(&stmt[idx].text)
        {
            let args = split_call_args_with_offsets(stmt, idx + 1, close);
            let str_args: Vec<Option<String>> = args
                .iter()
                .map(|&(a, rel)| resolve_arg_string_literal(a, base + rel, state))
                .collect();
            if str_args.iter().any(Option::is_some) {
                let mut map = collector.borrow_mut();
                let entry = map.entry(stmt[idx].text.clone()).or_default();
                if entry.len() < 64 {
                    entry.push(str_args);
                }
            }
        }
    }
}

/// Record the argument ranges of direct calls to the unit's `static` functions.
fn collect_static_call_args(
    stmt: &[Token],
    state: &FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
) {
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
}

#[allow(clippy::too_many_arguments)]
fn read_simple_stmt(
    stmt: &[Token],
    stmt_base: Option<usize>,
    unit_path: &str,
    function: &str,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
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

    // 2a. During pass 1, record joined argument refinements for direct calls to
    //     intra-unit `static` functions, and string-literal arguments for
    //     reachable intra-unit calls.
    collect_static_call_args(stmt, state, defines, contracts);
    collect_caller_str_args(stmt, stmt_base, state);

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
            state.snprintf_rets.remove(&name);
            state.invalidate_paths_using(&name);
            if prev == "+"
                && let Some(k) = eval_const_expr(rhs, defines)
                && let Some(cur) = state.vars.get(&name).cloned()
            {
                let sum =
                    index_invalidation::computed(&cur.add_const(k), state.facts.int_type(&name));
                state.vars.insert(name, sum);
            } else if prev == "-"
                && let Some(k) = eval_const_expr(rhs, defines)
                && let Some(cur) = state.vars.get(&name).cloned()
            {
                let sum =
                    index_invalidation::computed(&cur.add_const(-k), state.facts.int_type(&name));
                state.vars.insert(name, sum);
            } else {
                state.reset_var(&name);
            }
            return;
        }
        if prev == "]" {
            // Subscript write `arr[idx] = rhs;`: `events::after_statement`.
            return;
        }
        if is_ident(prev) {
            let lhs_slice = &stmt[..eq - 1];
            if lhs_slice.len() == 1 && lhs_slice[0].text == "*" {
                // Dereference write `*p = rhs;` mutates memory, not pointer `p`:
                // `events::after_statement`.
                return;
            }
            let is_member_lhs = (lhs_slice.len() >= 2
                && lhs_slice[lhs_slice.len() - 2].text == "-"
                && lhs_slice[lhs_slice.len() - 1].text == ">")
                || lhs_slice.last().is_some_and(|t| t.text == ".");
            if !is_member_lhs {
                let type_tokens: Vec<&str> = lhs_slice.iter().map(|t| t.text.as_str()).collect();
                // `x = v` and `(unsigned) x` declare nothing.
                if !events::declares(stmt, prev) {
                } else if let Some(base) = base_refinement_for_type(&type_tokens) {
                    state.base_types.insert(prev.to_owned(), base);
                } else if let Some(elem_base) = base_refinement_for_ptr_type(&type_tokens) {
                    state.ptr_elem_types.insert(prev.to_owned(), elem_base);
                } else if let Some(st) = extract_struct_type_name(&type_tokens) {
                    state.var_struct_types.insert(prev.to_owned(), st);
                }
                let rhs = &stmt[eq + 1..];
                state.invalidate_paths_using(prev);
                state.forget_relations(prev);
                state.non_null_ptrs.remove(prev);
                if let Some(arr_base) = find_rhs_array_base(rhs, state).map(str::to_owned) {
                    state.may_alias_arrays.insert(prev.to_owned(), arr_base);
                }
                if rhs.len() == 1 && is_ident(&rhs[0].text) {
                    state.ptr_alias.insert(prev.to_owned(), rhs[0].text.clone());
                } else if rhs.len() == 5
                    && rhs[0].text == "&"
                    && is_ident(&rhs[1].text)
                    && rhs[2].text == "["
                    && rhs[3].text == "0"
                    && rhs[4].text == "]"
                {
                    state.ptr_alias.insert(prev.to_owned(), rhs[1].text.clone());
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
                state.drop_unstable_relations();
                let rhs_base = stmt_base.map(|b| b + eq + 1);
                if let Some(origin) = compute_snprintf_origin(rhs, rhs_base, function, state) {
                    state.snprintf_rets.insert(prev.to_owned(), origin);
                } else {
                    state.snprintf_rets.remove(prev);
                }
                let val = eval_index_expr(rhs, state, defines, contracts);
                let val = state.stored(prev, &val, rhs);
                state.vars.insert(prev.to_owned(), val);
            } else if let Some(member_key) = extract_path_key(&stmt[..eq]) {
                let rhs = &stmt[eq + 1..];
                let val = eval_index_expr(rhs, state, defines, contracts);
                // The member's type converts the value; a member of unknown
                // type may be a bit-field, which holds next to nothing.
                match state.member_int_type(&member_key) {
                    Some(ty) => {
                        let val = index_invalidation::converted(&val, state.expr_type(rhs), ty);
                        state.vars.insert(member_key, val);
                    }
                    None => {
                        state.vars.remove(&member_key);
                    }
                }
            }
        }
    } else if eq_pos.is_none() {
        // Bare scalar declaration `size_t i;` or `int idx;`.
        if stmt.len() >= 2
            && is_ident(&stmt[stmt.len() - 1].text)
            && events::declares(stmt, &stmt[stmt.len() - 1].text)
        {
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
    // 4. Steps `x++` / `x--`: `events::after_statement`.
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

/// One parsed `#if ... [#elif ...]* [#else ...] #endif` group within a
/// block's `conds` slice.
struct ConditionalGroup<'c> {
    /// Each arm's `(abs_start_tok, abs_end_tok, inner_conds)`.
    arms: Vec<(usize, usize, &'c [ConditionalMark])>,
    /// True if the group ended with an explicit `#else` arm.
    has_else: bool,
    /// Absolute token index immediately after `#endif`.
    end_tok: usize,
    /// Index in `conds` immediately after the matching `Close` mark.
    next_mark_idx: usize,
}

fn parse_conditional_group<'c>(
    conds: &'c [ConditionalMark],
    open_idx: usize,
    block_end_tok: usize,
) -> Option<ConditionalGroup<'c>> {
    if conds.get(open_idx)?.directive() != ConditionalDirective::Open {
        return None;
    }
    let mut arms = Vec::new();
    let mut arm_start_tok = conds[open_idx].token_index();
    let mut arm_start_mark = open_idx + 1;
    let mut has_else = false;
    let mut depth = 0usize;
    for (m_idx, &mark) in conds.iter().enumerate().skip(open_idx + 1) {
        match mark.directive() {
            ConditionalDirective::Open => depth += 1,
            ConditionalDirective::Alternative if depth == 0 => {
                if has_else {
                    return None;
                }
                let tok = mark.token_index();
                if tok > block_end_tok {
                    return None;
                }
                arms.push((arm_start_tok, tok, &conds[arm_start_mark..m_idx]));
                arm_start_tok = tok;
                arm_start_mark = m_idx + 1;
            }
            ConditionalDirective::Otherwise if depth == 0 => {
                if has_else {
                    return None;
                }
                let tok = mark.token_index();
                if tok > block_end_tok {
                    return None;
                }
                arms.push((arm_start_tok, tok, &conds[arm_start_mark..m_idx]));
                arm_start_tok = tok;
                arm_start_mark = m_idx + 1;
                has_else = true;
            }
            ConditionalDirective::Close => {
                if depth == 0 {
                    let tok = mark.token_index();
                    if tok > block_end_tok {
                        return None;
                    }
                    arms.push((arm_start_tok, tok, &conds[arm_start_mark..m_idx]));
                    return Some(ConditionalGroup {
                        arms,
                        has_else,
                        end_tok: tok,
                        next_mark_idx: m_idx + 1,
                    });
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/// Whether a conditional arm's tokens form a balanced sequence of complete
/// statements (so it can be walked independently and joined with sibling arms).
fn arm_is_statement_balanced(arm_tokens: &[Token]) -> bool {
    if arm_tokens.is_empty() {
        return true;
    }
    if arm_tokens[0].text == "else" {
        return false;
    }
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    for tok in arm_tokens {
        match tok.text.as_str() {
            "{" => brace_depth += 1,
            "}" => {
                if brace_depth == 0 {
                    return false;
                }
                brace_depth -= 1;
            }
            "(" => paren_depth += 1,
            ")" => {
                if paren_depth == 0 {
                    return false;
                }
                paren_depth -= 1;
            }
            "[" => bracket_depth += 1,
            "]" => {
                if bracket_depth == 0 {
                    return false;
                }
                bracket_depth -= 1;
            }
            _ => {}
        }
    }
    if brace_depth != 0 || paren_depth != 0 || bracket_depth != 0 {
        return false;
    }
    matches!(
        arm_tokens.last().map(|t| t.text.as_str()),
        Some(";" | "}" | ":")
    )
}

/// Return the index range `(lo, hi)` within `conds[start_mark..]` belonging to
/// the absolute token range `[sub_start..sub_end]`: all marks strictly before
/// `sub_end`, plus any `Close` marks at `sub_end` that close an `Open` opened
/// inside this range.
fn slice_conds_for_range(
    conds: &[ConditionalMark],
    start_mark: usize,
    sub_start: usize,
    sub_end: usize,
) -> (usize, usize) {
    let mut lo = start_mark;
    while lo < conds.len() && conds[lo].token_index() < sub_start {
        lo += 1;
    }
    let mut hi = lo;
    let mut open_depth = 0usize;
    while hi < conds.len() {
        let m = conds[hi];
        if m.token_index() < sub_end {
            match m.directive() {
                ConditionalDirective::Open => open_depth += 1,
                ConditionalDirective::Close => open_depth = open_depth.saturating_sub(1),
                _ => {}
            }
            hi += 1;
        } else if m.token_index() == sub_end
            && open_depth > 0
            && m.directive() == ConditionalDirective::Close
        {
            open_depth -= 1;
            hi += 1;
        } else {
            break;
        }
    }
    (lo, hi)
}

#[allow(clippy::too_many_arguments)]
fn walk_block(
    tokens: &[Token],
    base: usize,
    conds: &[ConditionalMark],
    unit_path: &str,
    function: &str,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    let context = events::Context {
        unit_path,
        function,
        defines,
        contracts,
    };
    let mut i = 0usize;
    let mut mark_idx = 0usize;
    while i < tokens.len() {
        let abs_i = base + i;
        while mark_idx < conds.len() && conds[mark_idx].token_index() < abs_i {
            state.widen_for_conditional();
            mark_idx += 1;
        }
        if mark_idx < conds.len() && conds[mark_idx].token_index() == abs_i {
            if conds[mark_idx].directive() == ConditionalDirective::Open
                && let Some(group) = parse_conditional_group(conds, mark_idx, base + tokens.len())
                && group.arms.iter().all(|&(s, e, _)| {
                    let rs = s.saturating_sub(base).min(tokens.len());
                    let re = e.saturating_sub(base).min(tokens.len());
                    arm_is_statement_balanced(&tokens[rs..re])
                })
                && !tokens
                    .get(group.end_tok.saturating_sub(base))
                    .is_some_and(|t| t.text == "else")
            {
                let entry_state = state.clone();
                let mut arm_outcomes: Vec<(FlowState, bool)> = Vec::new();
                for &(arm_start_tok, arm_end_tok, arm_conds) in &group.arms {
                    let rel_start = arm_start_tok.saturating_sub(base).min(tokens.len());
                    let rel_end = arm_end_tok.saturating_sub(base).min(tokens.len());
                    let arm_tokens = &tokens[rel_start..rel_end];
                    let mut arm_state = entry_state.clone();
                    walk_block(
                        arm_tokens,
                        arm_start_tok,
                        arm_conds,
                        unit_path,
                        function,
                        &mut arm_state,
                        defines,
                        contracts,
                        report,
                    );
                    let arm_exits = arm_conds.is_empty() && events::always_leaves(arm_tokens);
                    arm_outcomes.push((arm_state, arm_exits));
                }
                if !group.has_else {
                    arm_outcomes.push((entry_state, false));
                }
                let any_falls_through = arm_outcomes.iter().any(|(_, exits)| !*exits);
                let mut joined: Option<FlowState> = None;
                for (arm_state, exits) in arm_outcomes {
                    if any_falls_through && exits {
                        continue;
                    }
                    match &mut joined {
                        None => joined = Some(arm_state),
                        Some(acc) => acc.join_conditional_arm(&arm_state),
                    }
                }
                if let Some(joined_state) = joined {
                    *state = joined_state;
                }
                i = group.end_tok.saturating_sub(base);
                mark_idx = group.next_mark_idx;
                continue;
            }
            // Unbalanced or non-statement-level directive: consume mark and
            // widen state fail-closed.
            state.widen_for_conditional();
            mark_idx += 1;
            continue;
        }
        match tokens[i].text.as_str() {
            "if" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let cond = &tokens[i + 2..close_paren];
                    let (c_lo, c_hi) =
                        slice_conds_for_range(conds, mark_idx, base + i, base + close_paren + 1);
                    let cond_has_pp = c_lo < c_hi;
                    events::read_condition(cond, state, context, report);
                    let then_start = close_paren + 1;
                    let then_end = find_stmt_end(tokens, then_start);
                    let then_slice = &tokens[then_start..then_end];
                    let (t_lo, t_hi) =
                        slice_conds_for_range(conds, c_hi, base + then_start, base + then_end);
                    let then_conds = &conds[t_lo..t_hi];

                    let entry_gated = state.gated_by_unproved_guard;
                    let pure_snprintf_guard =
                        !cond_has_pp && is_pure_snprintf_ret_guard(cond, state);
                    let mut then_state = state.clone();
                    if !pure_snprintf_guard {
                        then_state.gated_by_unproved_guard = true;
                    }
                    if !cond_has_pp {
                        update_nul_termination_from_stmt(cond, &mut then_state, defines, contracts);
                        narrow_state_by_condition(cond, true, &mut then_state, defines, contracts);
                    }
                    walk_stmt_or_block(
                        then_slice,
                        base + then_start,
                        then_conds,
                        unit_path,
                        function,
                        &mut then_state,
                        defines,
                        contracts,
                        report,
                    );

                    if tokens.get(then_end).is_some_and(|t| t.text == "else") {
                        let else_is_pp =
                            t_hi < conds.len() && conds[t_hi].token_index() == base + then_end;
                        let else_start = then_end + 1;
                        let else_end = find_stmt_end(tokens, else_start);
                        let else_slice = &tokens[else_start..else_end];
                        let (e_lo, e_hi) =
                            slice_conds_for_range(conds, t_hi, base + else_start, base + else_end);
                        let else_conds = &conds[e_lo..e_hi];
                        let mut else_state = state.clone();
                        if !pure_snprintf_guard {
                            else_state.gated_by_unproved_guard = true;
                        }
                        if !cond_has_pp {
                            narrow_state_by_condition(
                                cond,
                                false,
                                &mut else_state,
                                defines,
                                contracts,
                            );
                        }
                        walk_stmt_or_block(
                            else_slice,
                            base + else_start,
                            else_conds,
                            unit_path,
                            function,
                            &mut else_state,
                            defines,
                            contracts,
                            report,
                        );
                        let then_exits = !cond_has_pp
                            && then_conds.is_empty()
                            && events::always_leaves(then_slice);
                        let else_exits = !cond_has_pp
                            && !else_is_pp
                            && else_conds.is_empty()
                            && events::always_leaves(else_slice);
                        if then_exits && !else_exits {
                            if else_is_pp {
                                else_state.join_with(state);
                            }
                            *state = else_state;
                        } else if else_exits && !then_exits {
                            *state = then_state;
                        } else {
                            then_state.join_with(&else_state);
                            if else_is_pp {
                                then_state.join_with(state);
                            }
                            then_state.gated_by_unproved_guard = entry_gated;
                            *state = then_state;
                        }
                        i = else_end;
                        mark_idx = e_hi;
                        continue;
                    }
                    if !cond_has_pp && then_conds.is_empty() && events::always_leaves(then_slice) {
                        narrow_state_by_condition(cond, false, state, defines, contracts);
                        if !pure_snprintf_guard {
                            state.gated_by_unproved_guard = true;
                        }
                    } else {
                        // Implicit `else` path satisfies `!cond`: narrow before joining
                        // so clamp-in-place idioms (`if (len > MAX) len = MAX;`) retain
                        // `hi <= MAX`.
                        let mut else_state = state.clone();
                        if !cond_has_pp {
                            narrow_state_by_condition(
                                cond,
                                false,
                                &mut else_state,
                                defines,
                                contracts,
                            );
                        }
                        else_state.join_with(&then_state);
                        else_state.gated_by_unproved_guard = entry_gated;
                        *state = else_state;
                    }
                    i = then_end;
                    mark_idx = t_hi;
                    continue;
                }
            }
            "for" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let header = &tokens[i + 2..close_paren];
                    let body_end = find_stmt_end(tokens, close_paren + 1);
                    let (h_lo, h_hi) =
                        slice_conds_for_range(conds, mark_idx, base + i, base + close_paren + 1);
                    let header_has_pp = h_lo < h_hi;
                    let (b_lo, b_hi) =
                        slice_conds_for_range(conds, h_hi, base + close_paren + 1, base + body_end);
                    let body_conds = &conds[b_lo..b_hi];
                    // Split `for (init; cond; step)` on its `;`.
                    let parts: Vec<&[Token]> = header.split(|t| t.text == ";").collect();
                    let (init, condition, step) = match parts.as_slice() {
                        [init, condition, step] => (*init, *condition, *step),
                        _ => (header, &header[..0], header),
                    };
                    let mut loop_state = state.clone();
                    analyze_simple_stmt(
                        init,
                        Some(base + i + 2),
                        unit_path,
                        function,
                        &mut loop_state,
                        defines,
                        contracts,
                        report,
                    );
                    if header_has_pp {
                        loop_state.widen_for_conditional();
                    }
                    let parts = events::Loop {
                        condition,
                        step,
                        body: &tokens[close_paren + 1..body_end],
                        body_base: base + close_paren + 1,
                        body_conds,
                        body_first: false,
                        cond_has_pp: header_has_pp,
                        step_has_pp: header_has_pp,
                    };
                    let prefixes = if header_has_pp || !body_conds.is_empty() {
                        Vec::new()
                    } else {
                        validated_prefix::validated_by(init, parts, &loop_state, defines)
                    };
                    events::walk_loop(parts, &mut loop_state, context, report);
                    loop_state.validated_prefixes.extend(prefixes);
                    loop_state.leave_scope_of(&events::declared_in(init), state);
                    state.leave_scope(loop_state);
                    i = body_end;
                    mark_idx = b_hi;
                    continue;
                }
            }
            "while" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let body_end = find_stmt_end(tokens, close_paren + 1);
                    let (c_lo, c_hi) =
                        slice_conds_for_range(conds, mark_idx, base + i, base + close_paren + 1);
                    let (b_lo, b_hi) =
                        slice_conds_for_range(conds, c_hi, base + close_paren + 1, base + body_end);
                    let parts = events::Loop {
                        condition: &tokens[i + 2..close_paren],
                        step: &tokens[..0],
                        body: &tokens[close_paren + 1..body_end],
                        body_base: base + close_paren + 1,
                        body_conds: &conds[b_lo..b_hi],
                        body_first: false,
                        cond_has_pp: c_lo < c_hi,
                        step_has_pp: false,
                    };
                    events::walk_loop(parts, state, context, report);
                    i = body_end;
                    mark_idx = b_hi;
                    continue;
                }
            }
            "do" => {
                let body_end = find_stmt_end(tokens, i + 1);
                let close_paren = (tokens.get(body_end).is_some_and(|t| t.text == "while")
                    && tokens.get(body_end + 1).is_some_and(|t| t.text == "("))
                .then(|| matching(tokens, body_end + 1, "(", ")"))
                .flatten();
                let next_i = match close_paren {
                    Some(close) if tokens.get(close + 1).is_some_and(|t| t.text == ";") => {
                        close + 2
                    }
                    Some(close) => close + 1,
                    None => body_end,
                };
                let (b_lo, b_hi) =
                    slice_conds_for_range(conds, mark_idx, base + i + 1, base + body_end);
                let (c_lo, c_hi) =
                    slice_conds_for_range(conds, b_hi, base + body_end, base + next_i);
                let parts = events::Loop {
                    condition: close_paren
                        .map_or(&tokens[..0], |close| &tokens[body_end + 2..close]),
                    step: &tokens[..0],
                    body: &tokens[i + 1..body_end],
                    body_base: base + i + 1,
                    body_conds: &conds[b_lo..b_hi],
                    body_first: true,
                    cond_has_pp: c_lo < c_hi,
                    step_has_pp: false,
                };
                events::walk_loop(parts, state, context, report);
                i = next_i;
                mark_idx = c_hi;
                continue;
            }
            "switch" if tokens.get(i + 1).is_some_and(|t| t.text == "(") => {
                if let Some(close_paren) = matching(tokens, i + 1, "(", ")") {
                    let expr = &tokens[i + 2..close_paren];
                    let (_, c_hi) =
                        slice_conds_for_range(conds, mark_idx, base + i, base + close_paren + 1);
                    events::read_condition(expr, state, context, report);
                    let body_start = close_paren + 1;
                    let body_end = find_stmt_end(tokens, body_start);
                    let body_slice = &tokens[body_start..body_end];
                    let (b_lo, b_hi) =
                        slice_conds_for_range(conds, c_hi, base + body_start, base + body_end);
                    let mut switch_state = state.clone();
                    let breaks = events::JumpExit::default();
                    switch_state.switch_entry = Some(Rc::new(state.clone()));
                    switch_state.breaks = Some(Rc::clone(&breaks));
                    walk_stmt_or_block(
                        body_slice,
                        base + body_start,
                        &conds[b_lo..b_hi],
                        unit_path,
                        function,
                        &mut switch_state,
                        defines,
                        contracts,
                        report,
                    );
                    state.join_with(&switch_state);
                    events::join_jump(state, &breaks);
                    i = body_end;
                    mark_idx = b_hi;
                    continue;
                }
            }
            "case" => {
                // Skip `case EXPR:` label so the following statements are walked normally.
                if let Some(colon) = tokens[i + 1..].iter().position(|t| t.text == ":") {
                    state.enter_case();
                    i += colon + 2;
                    continue;
                }
            }
            "default" if tokens.get(i + 1).is_some_and(|t| t.text == ":") => {
                state.enter_case();
                i += 2;
                continue;
            }
            "break" => events::record_jump(state.breaks.as_ref(), state),
            "continue" => events::record_jump(state.continues.as_ref(), state),
            "goto" => {
                if let Some(label) = tokens.get(i + 1) {
                    state.record_goto(&label.text);
                }
            }
            _ if is_ident(&tokens[i].text) && tokens.get(i + 1).is_some_and(|t| t.text == ":") => {
                state.enter_label(&tokens[i..i + 2], contracts);
                i += 2;
                continue;
            }
            "{" => {
                if let Some(close) = matching(tokens, i, "{", "}") {
                    let (b_lo, b_hi) =
                        slice_conds_for_range(conds, mark_idx, base + i + 1, base + close);
                    let mut inner = state.clone();
                    walk_block(
                        &tokens[i + 1..close],
                        base + i + 1,
                        &conds[b_lo..b_hi],
                        unit_path,
                        function,
                        &mut inner,
                        defines,
                        contracts,
                        report,
                    );
                    inner.leave_scope_of(&events::declared_in(&tokens[i + 1..close]), state);
                    state.join_with(&inner);
                    i = close + 1;
                    mark_idx = b_hi;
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
                let (h_lo, h_hi) =
                    slice_conds_for_range(conds, mark_idx, base + i, base + close_paren + 1);
                let (b_lo, b_hi) = slice_conds_for_range(
                    conds,
                    h_hi,
                    base + close_paren + 1,
                    base + close_brace + 1,
                );
                // The macro may assign any name of its header on each pass.
                let header = &tokens[i + 2..close_paren];
                for token in header {
                    if is_ident(&token.text) {
                        state.forget_name(&token.text);
                    }
                }
                let parts = events::Loop {
                    condition: &tokens[i..=close_paren],
                    step: &tokens[..0],
                    body: &tokens[close_paren + 1..=close_brace],
                    body_base: base + close_paren + 1,
                    body_conds: &conds[b_lo..b_hi],
                    body_first: false,
                    cond_has_pp: h_lo < h_hi,
                    step_has_pp: false,
                };
                events::walk_loop(parts, state, context, report);
                for token in header {
                    if is_ident(&token.text) {
                        state.forget_name(&token.text);
                    }
                }
                i = close_brace + 1;
                mark_idx = b_hi;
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
        let (s_lo, s_hi) = slice_conds_for_range(conds, mark_idx, base + i, base + end);
        analyze_simple_stmt(
            stmt,
            Some(base + i),
            unit_path,
            function,
            state,
            defines,
            contracts,
            report,
        );
        if s_lo < s_hi {
            state.widen_for_conditional();
        }
        mark_idx = s_hi;
        i = end.max(i + 1);
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_stmt_or_block(
    tokens: &[Token],
    base: usize,
    conds: &[ConditionalMark],
    unit_path: &str,
    function: &str,
    state: &mut FlowState,
    defines: &BTreeMap<String, i128>,
    contracts: &ArrayBoundsContractTable,
    report: &mut ArrayBoundsReport,
) {
    let wraps_braces = conds
        .iter()
        .any(|m| m.token_index() == base || m.token_index() == base + tokens.len());
    if !wraps_braces
        && tokens.len() >= 2
        && tokens[0].text == "{"
        && matching(tokens, 0, "{", "}") == Some(tokens.len() - 1)
    {
        let block = &tokens[1..tokens.len() - 1];
        let outer = state.clone();
        walk_block(
            block,
            base + 1,
            conds,
            unit_path,
            function,
            state,
            defines,
            contracts,
            report,
        );
        state.leave_scope_of(&events::declared_in(block), &outer);
    } else {
        walk_block(
            tokens, base, conds, unit_path, function, state, defines, contracts, report,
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

/// The names a parameter list declares hide file-scope arrays of those names.
fn hide_arrays(param_tokens: &[Token], state: &mut FlowState) {
    for token in param_tokens {
        state.arrays.remove(&token.text);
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
            let ret = declared_return_type(&tokens[header_start..idx]);
            if is_static
                && let Some(range) = const_return_range_of_body(body, defines)
                && held_value(range.0, ret).is_some()
                && held_value(range.1, ret).is_some()
            {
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
        let (tokens, conditionals) = tokenize_with_conditionals(&active_source);
        let static_ret_ranges = Rc::new(collect_static_const_return_ranges(&tokens, &unit_defines));
        let static_helpers = Rc::new(collect_static_helpers(&tokens));
        let struct_field_types = Rc::new(collect_struct_field_types(&tokens));
        let unit_facts = Rc::new(events::UnitFacts::of(&active_source, &tokens));
        // Every contract read below speaks of a callee, and of the library's
        // function: it says nothing of a body the unit gives that name.
        let contracts = &events::library_contracts(contracts, &tokens);

        // Collect top-level functions and file-scope fixed-size arrays once.
        struct UnitFunction<'a> {
            name: String,
            params: &'a [Token],
            body: &'a [Token],
            body_base: usize,
            body_conds: &'a [ConditionalMark],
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
                let body_base = close_paren + 2;
                let (c_lo, c_hi) = slice_conds_for_range(&conditionals, 0, body_base, close_brace);
                unit_funcs.push(UnitFunction {
                    name: tokens[idx].text.clone(),
                    params: &tokens[idx + 2..close_paren],
                    body: &tokens[body_base..close_brace],
                    body_base,
                    body_conds: &conditionals[c_lo..c_hi],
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
        // non-address-taken intra-unit `static` functions, and reachable
        // string-literal arguments for intra-unit calls.
        let token_string_literals = Rc::new(extract_token_string_literals(&active_source, &tokens));
        let unit_func_names: Rc<BTreeSet<String>> =
            Rc::new(unit_funcs.iter().map(|f| f.name.clone()).collect());
        let call_args_collector = Rc::new(std::cell::RefCell::new(BTreeMap::new()));
        let caller_str_args_collector = Rc::new(std::cell::RefCell::new(BTreeMap::new()));
        let line_char_literals = Rc::new(validated_prefix::character_constants(
            &active_source,
            &tokens,
        ));
        if !static_helpers.is_empty() || unit_funcs.len() > 1 {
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
            for func in &unit_funcs {
                let (param_names, is_variadic) = parse_func_param_names(func.params);
                let mut state = FlowState {
                    arrays: func.visible_arrays.clone(),
                    static_ret_ranges: Rc::clone(&static_ret_ranges),
                    static_helpers: Rc::clone(&static_helpers),
                    struct_field_types: Rc::clone(&struct_field_types),
                    static_call_args: Some(Rc::clone(&call_args_collector)),
                    line_char_literals: Rc::clone(&line_char_literals),
                    token_string_literals: Rc::clone(&token_string_literals),
                    caller_str_args_collector: Some(Rc::clone(&caller_str_args_collector)),
                    param_names: Rc::new(param_names),
                    is_variadic,
                    unit_func_names: Rc::clone(&unit_func_names),
                    facts: Rc::new(events::FunctionFacts::of(
                        &unit_facts,
                        func.params,
                        func.body,
                        contracts,
                    )),
                    ..Default::default()
                };
                hide_arrays(func.params, &mut state);
                seed_param_types(func.params, &mut state);
                walk_block(
                    func.body,
                    func.body_base,
                    func.body_conds,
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
        let collected_caller_str_args = Rc::new(caller_str_args_collector.borrow().clone());

        // Pass 2: real bounds check, seeding non-address-taken `static` helpers
        // with the sound join of all in-unit call-site argument refinements.
        for func in &unit_funcs {
            let (param_names, is_variadic) = parse_func_param_names(func.params);
            let mut state = FlowState {
                arrays: func.visible_arrays.clone(),
                static_ret_ranges: Rc::clone(&static_ret_ranges),
                static_helpers: Rc::clone(&static_helpers),
                struct_field_types: Rc::clone(&struct_field_types),
                line_char_literals: Rc::clone(&line_char_literals),
                token_string_literals: Rc::clone(&token_string_literals),
                caller_str_args: Rc::clone(&collected_caller_str_args),
                param_names: Rc::new(param_names),
                is_variadic,
                unit_func_names: Rc::clone(&unit_func_names),
                facts: Rc::new(events::FunctionFacts::of(
                    &unit_facts,
                    func.params,
                    func.body,
                    contracts,
                )),
                ..Default::default()
            };
            hide_arrays(func.params, &mut state);
            seed_param_types(func.params, &mut state);
            if let Some((param_names, ..)) = static_helpers.get(&func.name)
                && !is_function_address_taken(&tokens, &func.name)
                && !unit_facts.macro_mentions(&func.name)
                && let Some(arg_refs) = collected_call_args.get(&func.name)
                && arg_refs.len() == param_names.len()
            {
                for (pname, aref) in param_names.iter().zip(arg_refs.iter()) {
                    // The parameter's type converts the argument.
                    let aref = state.stored(pname, aref, &[]);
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
                func.body_base,
                func.body_conds,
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
    memset(buf, 0, sizeof(buf));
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
        ptrdiff_t len = zone_id - out_host;
        if (len < INET6_ADDRSTRLEN) {
            addr_buf[len] = '\0';
        }
    }

    /* 4. X509_digest out_range 0..64 + EVP_MAX_MD_SIZE * 2 + 1 == 129 */
    X509_digest(cert, md, digest, &digest_len);
    unsigned int digest_count = digest_len;
    for (int i = 0; i < (int) digest_count; i++) {
        snprintf(&hex[i * 2], 3, "%02X", digest[i]);
    }
    hex[digest_count * 2] = '\0';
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

        // Card ARRAY-BOUNDS-INDEX-INVALIDATION: the same shapes where the
        // proved range does not reach the access. A pointer difference may not
        // fit in `int`, and a later call may write an object whose address an
        // earlier one was given.
        for (from, to, unproved) in [
            ("ptrdiff_t len", "int len", 1),
            ("digest_count * 2", "digest_len * 2", 1),
            ("(int) digest_count", "(int) digest_len", 2),
        ] {
            let source = ok_src.replace(from, to);
            assert_ne!(source, ok_src);
            let report = analyze_c_units_array_bounds_with_contracts(
                &[("changed_post.c".into(), source)],
                &contracts,
            );
            assert_eq!(report.verdict, RefinementVerdict::Unknown, "{to}");
            assert_eq!(report.unknown_accesses, unproved, "{to}");
        }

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
        ptrdiff_t len = zone_id - out_host;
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
    ptrdiff_t len;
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
        // An offset above INT_MAX is negative as an `int`, and passes the test.
        let narrowed = src.replace("ptrdiff_t len;", "int len;");
        let narrowed = analyze_c_units_array_bounds_with_contracts(
            &[("fb_cases.c".into(), narrowed)],
            &contracts,
        );
        assert_eq!(
            narrowed.function_verdicts.get("ok_generic_strchr_addr_buf"),
            Some(&RefinementVerdict::Unknown)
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

    #[test]
    fn memcpy_to_local_array_preserves_address_taken_len_while_pointer_dest_stays_unknown() {
        let src = r#"
void ok_memcpy_local_array_after_out_len(const char *src) {
    int len;
    char tmp[256];
    lookup_len(&len);
    if (len > sizeof(tmp) - 1) {
        return;
    }
    memcpy(tmp, src, len);
    tmp[len] = '\0';
}

void unk_memcpy_pointer_dest_after_out_len(char *dst, const char *src) {
    int len;
    char tmp[256];
    lookup_len(&len);
    if (len > sizeof(tmp) - 1) {
        return;
    }
    memcpy(dst, src, len);
    tmp[len] = '\0';
}
"#;
        let report = analyze_c_units_array_bounds(&[("memcpy_local.c".into(), src.into())]);
        assert_eq!(
            report
                .function_verdicts
                .get("ok_memcpy_local_array_after_out_len"),
            Some(&RefinementVerdict::Safe),
            "memcpy into disjoint automatic array must preserve bounded len: {:?}",
            report.diagnostics
        );
        assert_eq!(
            report
                .function_verdicts
                .get("unk_memcpy_pointer_dest_after_out_len"),
            Some(&RefinementVerdict::Unknown),
            "memcpy into arbitrary pointer dest may alias &len and must stay Unknown: {:?}",
            report.diagnostics
        );
        assert_eq!(report.unsafe_accesses, 0);
    }

    #[test]
    fn memset_zero_then_guarded_strncpy_preserves_nul_terminated_strlen_loop() {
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
        let src = r#"
void ok_memset_strncpy_strlen_loop(const char *s, size_t n) {
    char buf[32];
    size_t i;
    memset(buf, 0, sizeof(buf));
    if (n < sizeof(buf)) {
        strncpy(buf, s, n);
    } else {
        strncpy(buf, s, sizeof(buf) - 1);
    }
    for (i = 0; i < strlen(buf); i++) {
        if (buf[i] == '0') {
            break;
        }
    }
}
"#;
        let report = analyze_c_units_array_bounds_with_contracts(
            &[("memset_strncpy.c".into(), src.into())],
            &contracts,
        );
        assert_eq!(
            report
                .function_verdicts
                .get("ok_memset_strncpy_strlen_loop"),
            Some(&RefinementVerdict::Safe),
            "memset(0, sizeof) + bounded strncpy must preserve nul_terminated for strlen loop: {:?}",
            report.diagnostics
        );
        assert_eq!(report.unsafe_accesses, 0);
    }

    #[test]
    fn nested_loops_converge_fast_with_sound_verdicts() {
        // Card ARRAY-BOUNDS-AUDIT-TIME: 3-level nested loops with safe,
        // dependent-bound, unsafe off-by-one, and unknown-bound accesses, plus
        // a 5-level nest that would take exponential passes without inner-loop
        // settled-state reuse.
        let src = r#"
void ok_three_level_nest(void) {
    int a[8];
    int b[8];
    int c[8];
    int i, j, k;
    for (i = 0; i < 8; i++) {
        for (j = 0; j < 8; j++) {
            for (k = 0; k < 8; k++) {
                a[i] = b[j] + c[k];
            }
        }
    }
}

void ok_three_level_dependent_bounds(void) {
    int a[8];
    int i, j, k;
    for (i = 0; i < 8; i++) {
        for (j = 0; j < i; j++) {
            for (k = 0; k <= j; k++) {
                a[k] = i;
            }
        }
    }
}

void bad_three_level_off_by_one(void) {
    int a[8];
    int i, j, k;
    for (i = 0; i < 8; i++) {
        for (j = 0; j < 8; j++) {
            for (k = 0; k <= 8; k++) {
                a[k] = 0;
            }
        }
    }
}

void unk_three_level_outer_invalidated(int n) {
    int a[8];
    int i, j, k;
    for (i = 0; i < 8; i++) {
        for (j = 0; j < 8; j++) {
            for (k = 0; k < n; k++) {
                a[k] = 0;
            }
        }
    }
}

void ok_five_level_nest(void) {
    int a[4];
    int i0, i1, i2, i3, i4;
    for (i0 = 0; i0 < 4; i0++) {
        for (i1 = 0; i1 < 4; i1++) {
            for (i2 = 0; i2 < 4; i2++) {
                for (i3 = 0; i3 < 4; i3++) {
                    for (i4 = 0; i4 < 4; i4++) {
                        a[i0] = a[i1] + a[i2] + a[i3] + a[i4];
                    }
                }
            }
        }
    }
}
"#;
        let started = std::time::Instant::now();
        let report = analyze_c_units_array_bounds(&[("nested.c".into(), src.into())]);
        let elapsed = started.elapsed();

        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "3-level and 5-level nested loops must converge quickly, took {elapsed:?}"
        );
        assert_eq!(
            report.function_verdicts.get("ok_three_level_nest"),
            Some(&RefinementVerdict::Safe),
            "3-level bounded nest must be Safe: {:?}",
            report.diagnostics
        );
        assert_eq!(
            report
                .function_verdicts
                .get("ok_three_level_dependent_bounds"),
            Some(&RefinementVerdict::Safe),
            "3-level dependent-bound nest must be Safe: {:?}",
            report.diagnostics
        );
        assert_eq!(
            report.function_verdicts.get("bad_three_level_off_by_one"),
            Some(&RefinementVerdict::Unknown),
            "3-level off-by-one nest must never be Safe: {:?}",
            report.diagnostics
        );
        assert_eq!(
            report
                .function_verdicts
                .get("unk_three_level_outer_invalidated"),
            Some(&RefinementVerdict::Unknown),
            "3-level unbounded inner loop must stay Unknown: {:?}",
            report.diagnostics
        );
        assert_eq!(
            report.function_verdicts.get("ok_five_level_nest"),
            Some(&RefinementVerdict::Safe),
            "5-level bounded nest must be Safe: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn preprocessor_conditionals_join_arms_soundly_and_never_certify_oob_safe() {
        let src = r#"
void bad_if_else_oob_first_arm(void) {
    int a[4];
    int i;
#if FOO
    i = 9;
#else
    i = 1;
#endif
    a[i] = 0;
}

void bad_if_else_oob_second_arm(void) {
    int a[4];
    int i;
#ifdef FOO
    i = 1;
#else
    i = 9;
#endif
    a[i] = 0;
}

void ok_ifdef_both_arms_in_bounds(void) {
    int a[4];
    int i;
#ifdef FOO
    i = 1;
#else
    i = 2;
#endif
    a[i] = 0;
}

void bad_if_without_else_oob(void) {
    int a[4];
    int i = 1;
#if FOO
    i = 9;
#endif
    a[i] = 0;
}

void ok_if_without_else_both_in_bounds(void) {
    int a[4];
    int i = 1;
#if FOO
    i = 2;
#endif
    a[i] = 0;
}

void bad_if_without_else_uninit_implicit_arm(void) {
    int a[4];
    int i;
#ifndef FOO
    i = 1;
#endif
    a[i] = 0;
}

void bad_elif_chain_oob_arm(void) {
    int a[4];
    int i;
#if A
    i = 9;
#elif B
    i = 2;
#else
    i = 1;
#endif
    a[i] = 0;
}

void ok_elif_chain_all_in_bounds(void) {
    int a[4];
    int i;
#if A
    i = 0;
#elif B
    i = 2;
#else
    i = 3;
#endif
    a[i] = 0;
}

void bad_nested_if_oob(void) {
    int a[4];
    int i;
#if A
#if B
    i = 9;
#else
    i = 2;
#endif
#else
    i = 1;
#endif
    a[i] = 0;
}

void bad_conditional_early_return(int x) {
    int a[4];
    if (x < 0 || x >= 4) {
#if FOO
        return;
#endif
    }
    a[x] = 0;
}

void bad_mid_statement_conditional(void) {
    int a[4];
    int i = 9
#if FOO
        - 8
#endif
        ;
    a[i] = 0;
}

void bad_if0_elif_oob(void) {
    int a[4];
    int i;
#if 0
    i = 100;
#elif FOO
    i = 9;
#else
    i = 1;
#endif
    a[i] = 0;
}
"#;
        let report = analyze_c_units_array_bounds(&[("pp_cond.c".into(), src.into())]);
        let per_fn = &report.function_verdicts;
        for bad in [
            "bad_if_else_oob_first_arm",
            "bad_if_else_oob_second_arm",
            "bad_if_without_else_oob",
            "bad_if_without_else_uninit_implicit_arm",
            "bad_elif_chain_oob_arm",
            "bad_nested_if_oob",
            "bad_conditional_early_return",
            "bad_mid_statement_conditional",
            "bad_if0_elif_oob",
        ] {
            assert_ne!(
                per_fn.get(bad),
                Some(&RefinementVerdict::Safe),
                "{bad} must NOT be certified Safe: {:?}",
                report.diagnostics
            );
        }
        for good in [
            "ok_ifdef_both_arms_in_bounds",
            "ok_if_without_else_both_in_bounds",
            "ok_elif_chain_all_in_bounds",
        ] {
            assert_eq!(
                per_fn.get(good),
                Some(&RefinementVerdict::Safe),
                "{good} must prove Safe: {:?}",
                report.diagnostics
            );
        }
    }

    #[test]
    fn array_access_shapes_inventoried_fail_closed_and_bounded() {
        let src = r#"
void bad_ptr_arith_deref_unbounded(int i) {
    int a[4];
    *(a + i) = 1;
}

void bad_ptr_arith_deref_oob(void) {
    int a[4];
    *(a + 8) = 1;
}

void bad_ptr_arith_deref_commuted_unbounded(int i) {
    int a[4];
    *(i + a) = 1;
}

void ok_ptr_arith_deref_bounded(int i) {
    int a[4];
    if (i >= 0 && i < 4) {
        *(a + i) = 1;
    }
}

void bad_ptr_alias_subscript_unbounded(int i) {
    int a[4];
    int *p = a;
    p[i] = 1;
}

void bad_ptr_alias_subscript_oob(void) {
    int a[4];
    int *p = a;
    p[4] = 1;
}

void bad_ptr_alias_reassigned_unbounded(int i) {
    int a[4];
    int *p = a;
    p++;
    if (i >= 0 && i < 4) {
        p[i] = 1;
    }
}

void ok_ptr_alias_subscript_bounded(int i) {
    int a[4];
    int *p = a;
    if (i >= 0 && i < 4) {
        p[i] = 1;
    }
}

void bad_2d_inner_unbounded(int i) {
    int a[4][8];
    a[0][i] = 1;
}

void bad_2d_inner_oob(void) {
    int a[4][8];
    a[0][8] = 1;
}

void ok_2d_inner_bounded(int i) {
    int a[4][8];
    if (i >= 0 && i < 8) {
        a[0][i] = 1;
    }
}

void bad_2d_outer_unbounded(int i) {
    int a[4][8];
    a[i][0] = 1;
}

void bad_2d_outer_oob(void) {
    int a[4][8];
    a[4][0] = 1;
}

void ok_2d_outer_bounded(int i) {
    int a[4][8];
    if (i >= 0 && i < 4) {
        a[i][0] = 1;
    }
}

void bad_compound_assign_unbounded(int i) {
    int a[4] = {0};
    a[i] += 1;
}

void bad_compound_assign_oob(void) {
    int a[4] = {0};
    a[4] += 1;
}

void ok_compound_assign_bounded(int i) {
    int a[4] = {0};
    if (i >= 0 && i < 4) {
        a[i] += 1;
    }
}

void bad_post_inc_unbounded(int i) {
    int a[4] = {0};
    a[i]++;
}

void bad_post_inc_oob(void) {
    int a[4] = {0};
    a[4]++;
}

void ok_post_inc_bounded(int i) {
    int a[4] = {0};
    if (i >= 0 && i < 4) {
        a[i]++;
    }
}
"#;
        let report = analyze_c_units_array_bounds(&[("shapes.c".into(), src.into())]);
        let per_fn = &report.function_verdicts;
        for unknown_fn in [
            "bad_ptr_arith_deref_unbounded",
            "bad_ptr_arith_deref_commuted_unbounded",
            "bad_ptr_alias_subscript_unbounded",
            "bad_ptr_alias_reassigned_unbounded",
            "bad_2d_inner_unbounded",
            "bad_2d_outer_unbounded",
            "bad_compound_assign_unbounded",
            "bad_post_inc_unbounded",
        ] {
            assert_eq!(
                per_fn.get(unknown_fn),
                Some(&RefinementVerdict::Unknown),
                "{unknown_fn} must be inventoried as Unknown (fail-closed): {:?}",
                report.diagnostics
            );
        }
        for unsafe_fn in [
            "bad_ptr_arith_deref_oob",
            "bad_ptr_alias_subscript_oob",
            "bad_2d_inner_oob",
            "bad_2d_outer_oob",
            "bad_compound_assign_oob",
            "bad_post_inc_oob",
        ] {
            assert_eq!(
                per_fn.get(unsafe_fn),
                Some(&RefinementVerdict::Unsafe),
                "{unsafe_fn} must be inventoried as Unsafe: {:?}",
                report.diagnostics
            );
        }
        for safe_fn in [
            "ok_ptr_arith_deref_bounded",
            "ok_ptr_alias_subscript_bounded",
            "ok_2d_inner_bounded",
            "ok_2d_outer_bounded",
            "ok_compound_assign_bounded",
            "ok_post_inc_bounded",
        ] {
            assert_eq!(
                per_fn.get(safe_fn),
                Some(&RefinementVerdict::Safe),
                "{safe_fn} must prove Safe: {:?}",
                report.diagnostics
            );
        }
    }

    #[test]
    fn array_index_callee_write_set_positive_and_fail_closed_controls() {
        // Windows LLP64-safe fixture (__SIZE_TYPE__ for size_t).
        let src = r#"
void lookup_len(int *out);
void unknown_callee(void *dst, const void *src, __SIZE_TYPE__ n);
void *memcpy(void *dst, const void *src, __SIZE_TYPE__ n);
void *memmove(void *dst, const void *src, __SIZE_TYPE__ n);
void *memset(void *dst, int c, __SIZE_TYPE__ n);
char *strncpy(char *dst, const char *src, __SIZE_TYPE__ n);

struct Holder { int len; };
int g_len;

void ok_memcpy_disjoint_local_array(const char *src) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    memcpy(buf, src, i);
    buf[i] = '\0';
}

void ok_memmove_disjoint_local_array(const char *src) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    memmove(buf, src, i);
    buf[i] = '\0';
}

void ok_memset_disjoint_local_array(void) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    memset(buf, 0, i);
    buf[i] = '\0';
}

void ok_strncpy_disjoint_local_array(const char *src) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    strncpy(buf, src, i);
    buf[i] = '\0';
}

void bad_memcpy_overlap_addr_of_index(const char *src) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    memcpy(&i, src, sizeof(i));
    buf[i] = '\0';
}

void bad_memcpy_param_char_ptr(char *dst, const char *src) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    memcpy(dst, src, i);
    buf[i] = '\0';
}

void bad_memcpy_param_void_ptr(void *dst, const char *src) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    memcpy(dst, src, i);
    buf[i] = '\0';
}

void bad_memcpy_param_array_decays_to_ptr(char dst[64], const char *src) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    memcpy(dst, src, i);
    buf[i] = '\0';
}

void bad_memcpy_static_array_dst(const char *src) {
    int i;
    static char sbuf[64];
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    memcpy(sbuf, src, i);
    buf[i] = '\0';
}

void bad_memcpy_global_index(const char *src) {
    char buf[64];
    if (g_len < 0 || g_len > (int)(sizeof(buf) - 1)) { return; }
    memcpy(buf, src, g_len);
    buf[g_len] = '\0';
}

void bad_memcpy_static_index(const char *src) {
    static int s_len;
    char buf[64];
    lookup_len(&s_len);
    if (s_len < 0 || s_len > (int)(sizeof(buf) - 1)) { return; }
    memcpy(buf, src, s_len);
    buf[s_len] = '\0';
}

void bad_memcpy_pointer_reached_index(struct Holder *h, const char *src) {
    char buf[64];
    if (h->len < 0 || h->len > (int)(sizeof(buf) - 1)) { return; }
    memcpy(buf, src, h->len);
    buf[h->len] = '\0';
}

void bad_unknown_callee(const char *src) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    unknown_callee(buf, src, i);
    buf[i] = '\0';
}
"#;
        let report = analyze_c_units_array_bounds(&[("write_set.c".into(), src.into())]);
        let per_fn = &report.function_verdicts;
        for safe_fn in [
            "ok_memcpy_disjoint_local_array",
            "ok_memmove_disjoint_local_array",
            "ok_memset_disjoint_local_array",
            "ok_strncpy_disjoint_local_array",
        ] {
            assert_eq!(
                per_fn.get(safe_fn),
                Some(&RefinementVerdict::Safe),
                "{safe_fn} must prove Safe: {:?}",
                report.diagnostics
            );
        }
        for unknown_fn in [
            "bad_memcpy_overlap_addr_of_index",
            "bad_memcpy_param_char_ptr",
            "bad_memcpy_param_void_ptr",
            "bad_memcpy_param_array_decays_to_ptr",
            "bad_memcpy_static_array_dst",
            "bad_memcpy_global_index",
            "bad_memcpy_static_index",
            "bad_memcpy_pointer_reached_index",
            "bad_unknown_callee",
        ] {
            assert_eq!(
                per_fn.get(unknown_fn),
                Some(&RefinementVerdict::Unknown),
                "{unknown_fn} must stay Unknown (fail-closed): {:?}",
                report.diagnostics
            );
        }
        assert_eq!(report.unsafe_accesses, 0);

        // Redefined `memcpy` in the same translation unit must not be trusted.
        let redefined_src = r#"
void lookup_len(int *out);
void *memcpy(void *dst, const void *src, __SIZE_TYPE__ n) { (void)dst; (void)src; (void)n; return dst; }
void bad_redefined_memcpy(const char *src) {
    int i;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > (int)(sizeof(buf) - 1)) { return; }
    memcpy(buf, src, i);
    buf[i] = '\0';
}
"#;
        let redefined_report =
            analyze_c_units_array_bounds(&[("redefined_memcpy.c".into(), redefined_src.into())]);
        assert_eq!(
            redefined_report
                .function_verdicts
                .get("bad_redefined_memcpy"),
            Some(&RefinementVerdict::Unknown),
            "unit-defined memcpy must stay Unknown (fail-closed): {:?}",
            redefined_report.diagnostics
        );
    }

    #[test]
    fn fixed_array_write_bound_shapes_and_negative_controls() {
        // Card FIXED-ARRAY-WRITE-BOUND-SHAPES:
        // 1. Cast-and-`||` sizeof guard (`mk_http_parser.c:601`)
        // 2. Guard on a sum with non-negative operands (`mk_user.c:60`)
        // 3. Call return bounded by size argument (`rdkafka_offset.c:209`)
        let src = r#"
__SIZE_TYPE__ fread(void *ptr, __SIZE_TYPE__ size, __SIZE_TYPE__ nmemb, void *stream);
__SIZE_TYPE__ strftime(char *s, __SIZE_TYPE__ max, const char *fmt, const void *tm);
int snprintf(char *s, __SIZE_TYPE__ n, const char *fmt, ...);

/* Shape 1: cast-and-`||` sizeof guard */
int ok_cast_or_sizeof_size_t(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int ok_cast_or_sizeof_ulong_int(int len) {
    char tmp[64];
    if ((unsigned long) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int ok_cast_or_sizeof_ptrdiff(__PTRDIFF_TYPE__ len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int ok_cast_or_sizeof_swapped(int len) {
    char tmp[64];
    if (sizeof(tmp) - 1 < (__SIZE_TYPE__) len || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int ok_cast_or_sizeof_len_minus_1(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len - 1] = '\0';
    return 0;
}

int bad_cast_narrowing_i64_to_u32(long long len) {
    char tmp[64];
    if ((unsigned int) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_narrowing_size_to_u32(__SIZE_TYPE__ len) {
    char tmp[64];
    if ((unsigned int) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_wrong_bound_sizeof(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len > sizeof(tmp) || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_inverted_condition(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len <= sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_missing_guard(int len) {
    char tmp[64];
    tmp[len] = '\0';
    return 0;
}

int bad_cast_unsigned_lower_bound(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len < 1) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_sub32_unsigned_short(short len) {
    char tmp[50000];
    if ((unsigned short) len >= 40000) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

/* Shape 2: guard on a sum with non-negative operands */
int ok_sum_guard_signed_nonneg(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (limit + offset >= 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int ok_sum_guard_signed_sizeof(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (limit + offset >= sizeof(user)) { return -1; }
    user[limit] = '\0';
    return 0;
}

int ok_sum_guard_commuted(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (offset + limit >= 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int ok_sum_guard_swapped_cmp(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (64 <= limit + offset) { return -1; }
    user[limit] = '\0';
    return 0;
}

int ok_sum_guard_bounded_unsigned(__SIZE_TYPE__ limit, __SIZE_TYPE__ offset) {
    char user[64];
    if (limit > 1000 || offset > 1000) { return -1; }
    if (limit + offset >= sizeof(user)) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_negative_offset(int limit, int offset) {
    char user[64];
    if (limit < 0) { return -1; }
    if (limit + offset >= 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_negative_limit_signed_sizeof(int limit, int offset) {
    char user[64];
    if (offset < 0) { return -1; }
    if (limit + offset >= sizeof(user)) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_unbounded_unsigned_wrap(__SIZE_TYPE__ limit, __SIZE_TYPE__ offset) {
    char user[64];
    if (limit + offset >= sizeof(user)) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_wrong_bound(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (limit + offset > 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_inverted(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (limit + offset < 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_missing(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    user[limit] = '\0';
    return 0;
}

/* Shape 3: call return bounded by size argument (builtin C11) */
void ok_fread_builtin_sizeof_minus_1(void *fp) {
    char buf[64];
    __SIZE_TYPE__ r = fread(buf, 1, sizeof(buf) - 1, fp);
    buf[r] = '\0';
}

void ok_fread_bounded_var_arg(void *fp, __SIZE_TYPE__ cap) {
    char buf[64];
    if (cap >= sizeof(buf)) { return; }
    __SIZE_TYPE__ r = fread(buf, 1, cap, fp);
    buf[r] = '\0';
}

void ok_strftime_builtin_sizeof(const void *tm) {
    char buf[64];
    __SIZE_TYPE__ r = strftime(buf, sizeof(buf), "%Y", tm);
    buf[r] = '\0';
}

void bad_fread_wrong_bound_sizeof(void *fp) {
    char buf[64];
    __SIZE_TYPE__ r = fread(buf, 1, sizeof(buf), fp);
    buf[r] = '\0';
}

void bad_fread_unbounded_arg(void *fp, __SIZE_TYPE__ n) {
    char buf[64];
    __SIZE_TYPE__ r = fread(buf, 1, n, fp);
    buf[r] = '\0';
}

void bad_fread_negative_signed_arg(void *fp, int n) {
    char buf[64];
    if (n > 32) { return; }
    __SIZE_TYPE__ r = fread(buf, 1, n, fp);
    buf[r] = '\0';
}

void bad_snprintf_not_bounded(const char *s) {
    char buf[64];
    int r = snprintf(buf, sizeof(buf), "%s", s);
    if (r < 0) { return; }
    buf[r] = '\0';
}
"#;
        let report = analyze_c_units_array_bounds(&[("bound_shapes.c".into(), src.into())]);
        let per_fn = &report.function_verdicts;
        for ok_fn in [
            "ok_cast_or_sizeof_size_t",
            "ok_cast_or_sizeof_ulong_int",
            "ok_cast_or_sizeof_ptrdiff",
            "ok_cast_or_sizeof_swapped",
            "ok_cast_or_sizeof_len_minus_1",
            "ok_sum_guard_signed_nonneg",
            "ok_sum_guard_signed_sizeof",
            "ok_sum_guard_commuted",
            "ok_sum_guard_swapped_cmp",
            "ok_sum_guard_bounded_unsigned",
            "ok_fread_builtin_sizeof_minus_1",
            "ok_fread_bounded_var_arg",
            "ok_strftime_builtin_sizeof",
        ] {
            assert_eq!(
                per_fn.get(ok_fn),
                Some(&RefinementVerdict::Safe),
                "{ok_fn} must prove Safe: {:?}",
                report.diagnostics
            );
        }
        for bad_fn in [
            "bad_cast_narrowing_i64_to_u32",
            "bad_cast_narrowing_size_to_u32",
            "bad_cast_wrong_bound_sizeof",
            "bad_cast_inverted_condition",
            "bad_cast_missing_guard",
            "bad_cast_unsigned_lower_bound",
            "bad_cast_sub32_unsigned_short",
            "bad_sum_guard_negative_offset",
            "bad_sum_guard_negative_limit_signed_sizeof",
            "bad_sum_guard_unbounded_unsigned_wrap",
            "bad_sum_guard_wrong_bound",
            "bad_sum_guard_inverted",
            "bad_sum_guard_missing",
            "bad_fread_wrong_bound_sizeof",
            "bad_fread_unbounded_arg",
            "bad_fread_negative_signed_arg",
            "bad_snprintf_not_bounded",
        ] {
            assert_eq!(
                per_fn.get(bad_fn),
                Some(&RefinementVerdict::Unknown),
                "{bad_fn} must stay Unknown (fail-closed): {:?}",
                report.diagnostics
            );
        }
        assert_eq!(report.unsafe_accesses, 0);

        // Redefined `fread` in the same translation unit must not be trusted.
        let redefined_src = r#"
__SIZE_TYPE__ fread(void *ptr, __SIZE_TYPE__ size, __SIZE_TYPE__ nmemb, void *stream) {
    (void)ptr; (void)size; (void)nmemb; (void)stream;
    return 999;
}
void bad_redefined_fread(void *fp) {
    char buf[64];
    __SIZE_TYPE__ r = fread(buf, 1, sizeof(buf) - 1, fp);
    buf[r] = '\0';
}
"#;
        let redefined_report =
            analyze_c_units_array_bounds(&[("redefined_fread.c".into(), redefined_src.into())]);
        assert_eq!(
            redefined_report
                .function_verdicts
                .get("bad_redefined_fread"),
            Some(&RefinementVerdict::Unknown),
            "unit-defined fread must stay Unknown (fail-closed): {:?}",
            redefined_report.diagnostics
        );
    }

    #[test]
    fn log_vsnprintf_ret_overrun_route_trichotomy_and_fail_closed_controls() {
        // Card LOG-VSNPRINTF-RET-OVERRUN-ROUTE:
        // Use `__SIZE_TYPE__` (LP64/LLP64 portable) and no hosted headers.
        let payload_300 = "A".repeat(300);
        let payload_100 = "B".repeat(100);
        let src = format!(
            r#"
typedef void *va_list;
int snprintf(char *s, __SIZE_TYPE__ n, const char *fmt, ...);
int vsnprintf(char *s, __SIZE_TYPE__ n, const char *fmt, va_list ap);
void va_start(va_list ap, const char *fmt);
void va_end(va_list ap);

struct log_ctx {{
    void (*log_cb)(const char *msg);
    int log_level;
}};

void unsafe_direct_snprintf_literal(void) {{
    char buf[256];
    int ret = snprintf(buf, sizeof(buf) - 1, "{payload_300}");
    if (ret >= 0) {{
        buf[ret] = '\0';
    }}
}}

void unsafe_direct_snprintf_fmt_width(int x) {{
    char buf[32];
    int ret = snprintf(buf, sizeof(buf) - 1, "%40d", x);
    if (ret < 0) {{
        return;
    }}
    buf[ret] = '\0';
}}

void unsafe_vsnprintf_reachable_wrapper(const char *fmt, ...) {{
    char buf[256];
    va_list args;
    va_start(args, fmt);
    int ret = vsnprintf(buf, 255, fmt, args);
    va_end(args);
    if (ret >= 0) {{
        buf[ret] = '\0';
    }}
}}

void trigger_vsnprintf_overrun(void) {{
    unsafe_vsnprintf_reachable_wrapper("%s", "{payload_300}");
}}

void unsafe_snprintf_param_wrapper(const char *msg) {{
    char buf[256];
    int ret = snprintf(buf, 255, "%s", msg);
    if (ret >= 0) {{
        buf[ret] = '\0';
    }}
}}

void trigger_snprintf_overrun(void) {{
    unsafe_snprintf_param_wrapper("{payload_300}");
}}

void safe_guarded_lt_extent(const char *fmt, ...) {{
    char buf[256];
    va_list args;
    va_start(args, fmt);
    int ret = vsnprintf(buf, 255, fmt, args);
    va_end(args);
    if (ret >= 0 && ret < 256) {{
        buf[ret] = '\0';
    }}
}}

void safe_clamped_extent(void) {{
    char buf[256];
    int ret = snprintf(buf, 255, "{payload_300}");
    if (ret >= 0) {{
        if (ret >= 256) {{
            ret = 255;
        }}
        buf[ret] = '\0';
    }}
}}

void unk_cmt_log_print_nullable_cb(struct log_ctx *ctx, const char *fmt, ...) {{
    char buf[256];
    va_list args;
    if (!ctx->log_cb) {{
        return;
    }}
    va_start(args, fmt);
    int ret = vsnprintf(buf, 255, fmt, args);
    va_end(args);
    if (ret >= 0) {{
        buf[ret] = '\0';
    }}
}}

void trigger_cmt_log_print_overrun(struct log_ctx *ctx) {{
    unk_cmt_log_print_nullable_cb(ctx, "%s", "{payload_300}");
}}

void unk_if_cb_branch_overrun(struct log_ctx *ctx) {{
    char buf[256];
    if (ctx->log_cb) {{
        int ret = snprintf(buf, 255, "{payload_300}");
        if (ret >= 0) {{
            buf[ret] = '\0';
        }}
    }}
}}

void unk_short_caller_control(const char *fmt, ...) {{
    char buf[256];
    va_list args;
    va_start(args, fmt);
    int ret = vsnprintf(buf, 255, fmt, args);
    va_end(args);
    if (ret >= 0) {{
        buf[ret] = '\0';
    }}
}}

void trigger_short_control(void) {{
    unk_short_caller_control("%s", "{payload_100}");
}}

void unk_unproved_input_len(const char *s) {{
    char buf[256];
    int ret = snprintf(buf, 255, "%s", s);
    if (ret >= 0) {{
        buf[ret] = '\0';
    }}
}}
"#
        );

        let report = analyze_c_units_array_bounds(&[("log_vsnprintf.c".into(), src)]);
        let per_fn = &report.function_verdicts;

        for unsafe_fn in [
            "unsafe_direct_snprintf_literal",
            "unsafe_direct_snprintf_fmt_width",
            "unsafe_vsnprintf_reachable_wrapper",
            "unsafe_snprintf_param_wrapper",
        ] {
            assert_eq!(
                per_fn.get(unsafe_fn),
                Some(&RefinementVerdict::Unsafe),
                "{unsafe_fn} must be Unsafe (proved reachable snprintf/vsnprintf overrun): {:?}",
                report.diagnostics
            );
        }

        for safe_fn in ["safe_guarded_lt_extent", "safe_clamped_extent"] {
            assert_eq!(
                per_fn.get(safe_fn),
                Some(&RefinementVerdict::Safe),
                "{safe_fn} must prove Safe: {:?}",
                report.diagnostics
            );
        }

        for unk_fn in [
            "unk_cmt_log_print_nullable_cb",
            "unk_if_cb_branch_overrun",
            "unk_short_caller_control",
            "unk_unproved_input_len",
        ] {
            assert_eq!(
                per_fn.get(unk_fn),
                Some(&RefinementVerdict::Unknown),
                "{unk_fn} must stay Unknown (fail-closed): {:?}",
                report.diagnostics
            );
        }

        // Redefined `snprintf` in the same TU must not be modeled as C99 `snprintf`.
        let redefined_src = format!(
            r#"
int snprintf(char *s, __SIZE_TYPE__ n, const char *fmt, ...) {{
    return 0;
}}
void unk_redefined_snprintf(void) {{
    char buf[256];
    int ret = snprintf(buf, 255, "{payload_300}");
    if (ret >= 0) {{
        buf[ret] = '\0';
    }}
}}
"#
        );
        let redefined_report =
            analyze_c_units_array_bounds(&[("redefined_snprintf.c".into(), redefined_src)]);
        assert_eq!(
            redefined_report
                .function_verdicts
                .get("unk_redefined_snprintf"),
            Some(&RefinementVerdict::Unknown),
            "unit-defined snprintf must stay Unknown (fail-closed): {:?}",
            redefined_report.diagnostics
        );
    }
}
