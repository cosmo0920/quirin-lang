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

//! Card **W45-FB-LIST-FINITENESS-PREMISE** (gateway rule 48): a list-length
//! bound fact for an intrusive-list traversal, under a **declared**
//! list-finiteness premise (contract specification C04.22, grammar G05l)
//! that is **checked where its frame is established**.
//!
//! Like rule 44's counted measure, this is a **fact, not a verdict**: it is
//! recorded beside the loop-measure row, reads no custody state, and no
//! verdict reads it.
//!
//! **The admitted shape.** A `for` loop of rule 5l's header family, read from
//! Clang's typed AST of the preprocessed text:
//! `for (C = (H)->D; C != (H); C = C->D)` (plain) or
//! `for (C = (H)->D, N = C->D; C != (H); C = N, N = C->D)` (safe), `D` one
//! of `next`/`prev` throughout, where
//!
//! * `C` (and `N`) are automatic, non-volatile locals whose address is taken
//!   nowhere in the function and which nothing in the loop's condition or
//!   body writes;
//! * `H` is `&R->M` in both places, `R` the same automatic, non-volatile
//!   local or formal of type `struct TAG *`, never address-taken and not
//!   written in the loop, and `M` a `struct mk_list` or `struct cfl_list`
//!   member: the head's address is fixed for the whole loop;
//! * `TAG.M` is declared by a list-finiteness premise;
//! * the function calls no returns-twice function and holds no inline
//!   assembly or block literal, and the loop holds no label and no `case` of
//!   a `switch` outside it;
//! * the loop's **frame** — its body and every function the body can call,
//!   transitively — is established in the unit: every callee is a function
//!   the unit defines (or a C library function quirin-provider-libc's
//!   `libc/frame_effects.qv` declares to write no object, or
//!   `__builtin_expect`),
//!   no call is indirect, no body holds inline assembly, a block literal or
//!   an atomic expression, and no write in the frame may reach a list link
//!   (an assignment, compound assignment, `++` or `--` whose target is a
//!   record, a list pointer `struct mk_list *`/`struct cfl_list *` or a
//!   character object, other than a plain local or global variable of a
//!   non-record type).
//!
//! **The fact.** Under the premise, the list is a cycle of `n + 1` links
//! through its head, `n` its length at loop entry, and the frame writes no
//! link, so the cursor visits the `n` nodes in order and meets the head after
//! exactly `n` steps: the loop runs **at most `n = |H|` iterations** (fewer
//! when it leaves early), and `n - k` after `k` iterations is a measure that
//! is positive while the test holds and decreases by one per iteration
//! (`QCore.ListLengthBound`).
//!
//! Premises stated, not proved (trust boundary 28): the declared
//! list-finiteness premise itself; Clang's JSON AST is read faithfully; a
//! call to a function the unit defines runs that definition (no symbol
//! interposition); the program obeys C's effective-type rule (C11 6.5p7), so
//! a write through an lvalue that is neither a list pointer, a record nor a
//! character object does not modify a list link; and each declared frame
//! effect (a library function writes no object but `errno`, an `int`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;
use serde_json::Value;

use crate::legacy_c::C11TranslationUnit;
use qcore_contract::list_finiteness::ListFinitenessPremises;

/// The fact model's version.
pub const MODEL_VERSION: &str = "qcore-list-length-bound/1";

/// Card RUST-SIDE-CONTRACT-MIGRATION phase 2: quirin-provider-libc's
/// declared frame effects, the C library functions that write no object
/// (`object_writes == 0`). The module is the provider's reviewed text; its
/// digest is checked against that crate's `contract-inventory.lock` by the
/// tests.
pub const LIBC_FRAME_EFFECTS: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/frame_effects.qv");

/// The logical path of [`LIBC_FRAME_EFFECTS`] in quirin-provider-libc.
pub const LIBC_FRAME_EFFECTS_MODULE: &str = "libc/frame_effects.qv";

/// The C library functions a frame may call, bound from frame-effect
/// declarations (`qcore_contract::frame_effects`, `QCore.FrameEffectBinding`),
/// total or refused: a refused binding admits no library function.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ReadOnlyLibrary {
    callees: BTreeSet<String>,
    refused: Option<String>,
}

impl ReadOnlyLibrary {
    /// Bind every declaration of `modules` together (a callee two modules
    /// declare refuses, as one declared twice in one module does).
    pub fn from_modules(modules: &[&str]) -> Self {
        let mut declarations = Vec::new();
        for module in modules {
            match qcore_contract::frame_effects::read_declarations(module) {
                Ok(read) => declarations.extend(read),
                Err(error) => return Self::refused(error),
            }
        }
        match qcore_contract::frame_effects::bind(&declarations) {
            Ok(callees) => Self {
                callees,
                refused: None,
            },
            Err(error) => Self::refused(error.to_owned()),
        }
    }

    fn refused(error: String) -> Self {
        Self {
            callees: BTreeSet::new(),
            refused: Some(error),
        }
    }

    /// The production library: quirin-provider-libc's module alone.
    pub fn declared() -> &'static Self {
        static DECLARED: std::sync::OnceLock<ReadOnlyLibrary> = std::sync::OnceLock::new();
        DECLARED.get_or_init(|| Self::from_modules(&[LIBC_FRAME_EFFECTS]))
    }

    /// The bound C library functions (empty when refused).
    pub fn callees(&self) -> &BTreeSet<String> {
        &self.callees
    }

    /// Why the binding was refused, if it was.
    pub fn refusal(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    fn admits(&self, callee: &str) -> bool {
        crate::value_identity_builtins::is_two_arg_hint(callee) || self.callees.contains(callee)
    }
}

/// Why a loop carries no list-length bound fact. The codes are shared with
/// `QCore.ListLengthBound` (`ListRefusal.code`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum ListRefusal {
    /// Not a `for` loop of rule 5l's header family.
    NotAListTraversal,
    /// A cursor is written in the loop, address-taken or not an automatic,
    /// non-volatile local.
    CursorWritten,
    /// The head is not `&R->M` with `R` a local or formal and `M` a list
    /// member of `struct TAG`.
    HeadNotMember,
    /// The head's root `R` is written in the loop, address-taken or volatile.
    HeadRootNotStable,
    /// No list-finiteness premise declares `TAG.M` (or the premise file was
    /// rejected, which declares nothing).
    PremiseNotDeclared,
    /// A returns-twice call, inline assembly, a block literal or an atomic
    /// expression in the function or its frame.
    OpaqueControl,
    /// The loop holds a label or a `case` of a `switch` outside it.
    LabelInLoop,
    /// A write in the frame may reach a list link.
    FrameWritesLinks,
    /// A write or address-of in the frame may modify an intermediate pointer
    /// field of a multi-hop head `&R->F1->...->M`.
    FrameWritesHead,
    /// An indirect call in the frame.
    FrameIndirectCall,
    /// A callee in the frame that the unit does not define (and that is not
    /// a read-only library function of the table).
    FrameCalleeUndefined,
}

impl ListRefusal {
    pub fn code(self) -> &'static str {
        match self {
            Self::NotAListTraversal => "not-a-list-traversal",
            Self::CursorWritten => "cursor-written",
            Self::HeadNotMember => "head-not-member",
            Self::HeadRootNotStable => "head-root-not-stable",
            Self::PremiseNotDeclared => "premise-not-declared",
            Self::OpaqueControl => "opaque-control",
            Self::LabelInLoop => "label-in-loop",
            Self::FrameWritesLinks => "frame-writes-links",
            Self::FrameWritesHead => "frame-writes-head",
            Self::FrameIndirectCall => "frame-indirect-call",
            Self::FrameCalleeUndefined => "frame-callee-undefined",
        }
    }
}

/// The loop, abstracted to what the decision reads. Shared with
/// `QCore.ListLengthBound.ListShape`, field for field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ListShape {
    pub list_traversal: bool,
    pub cursor_stable: bool,
    pub head_member: bool,
    pub head_root_stable: bool,
    pub premise_declared: bool,
    pub opaque_control: bool,
    pub label_in_loop: bool,
    pub frame_writes_links: bool,
    pub frame_writes_head: bool,
    pub frame_indirect_call: bool,
    pub frame_callee_undefined: bool,
}

/// The decision (`QCore.ListLengthBound.decide`): `None` when admitted,
/// otherwise the first failing gate in this precedence.
pub fn decide(shape: &ListShape) -> Option<ListRefusal> {
    [
        (!shape.list_traversal, ListRefusal::NotAListTraversal),
        (!shape.cursor_stable, ListRefusal::CursorWritten),
        (!shape.head_member, ListRefusal::HeadNotMember),
        (!shape.head_root_stable, ListRefusal::HeadRootNotStable),
        (!shape.premise_declared, ListRefusal::PremiseNotDeclared),
        (shape.opaque_control, ListRefusal::OpaqueControl),
        (shape.label_in_loop, ListRefusal::LabelInLoop),
        (shape.frame_writes_links, ListRefusal::FrameWritesLinks),
        (shape.frame_writes_head, ListRefusal::FrameWritesHead),
        (shape.frame_indirect_call, ListRefusal::FrameIndirectCall),
        (
            shape.frame_callee_undefined,
            ListRefusal::FrameCalleeUndefined,
        ),
    ]
    .into_iter()
    .find_map(|(fails, refusal)| fails.then_some(refusal))
}

/// One shared vector: the shape's gates, in [`ListShape`]'s field order, and
/// the expected code.
pub type ListDecideVector = ([bool; 11], &'static str);

/// Identical to `QCore.ListLengthBound.decideVectors`.
pub const LIST_DECIDE_VECTORS: &[ListDecideVector] = &[
    // A read-only traversal of a declared head (`flb_output_get_instance`).
    (
        [
            true, true, true, true, true, false, false, false, false, false, false,
        ],
        "admitted",
    ),
    // `sched_timer_coro_get_id`'s `while` loop.
    (
        [
            false, false, false, false, false, false, false, false, false, false, false,
        ],
        "not-a-list-traversal",
    ),
    // The cursor reassigned in the body.
    (
        [
            true, false, true, true, true, false, false, false, false, false, false,
        ],
        "cursor-written",
    ),
    // A formal list pointer (`flb_engine_destroy_tasks`' `tasks`).
    (
        [
            true, true, false, false, false, false, false, false, false, false, false,
        ],
        "head-not-member",
    ),
    // The root rebound in the body.
    (
        [
            true, true, true, false, true, false, false, false, false, false, false,
        ],
        "head-root-not-stable",
    ),
    // An undeclared head.
    (
        [
            true, true, true, true, false, false, false, false, false, false, false,
        ],
        "premise-not-declared",
    ),
    (
        [
            true, true, true, true, true, true, false, false, false, false, false,
        ],
        "opaque-control",
    ),
    (
        [
            true, true, true, true, true, false, true, false, false, false, false,
        ],
        "label-in-loop",
    ),
    // `mk_list_add` in the frame, beside an undefined callee: the link write
    // is reported.
    (
        [
            true, true, true, true, true, false, false, true, false, false, true,
        ],
        "frame-writes-links",
    ),
    // An intermediate pointer field of a multi-hop head written or addressed
    // in the frame, beside an undefined callee.
    (
        [
            true, true, true, true, true, false, false, false, true, false, true,
        ],
        "frame-writes-head",
    ),
    (
        [
            true, true, true, true, true, false, false, false, false, true, true,
        ],
        "frame-indirect-call",
    ),
    // `flb_log_print`, defined in another unit.
    (
        [
            true, true, true, true, true, false, false, false, false, false, true,
        ],
        "frame-callee-undefined",
    ),
];

/// Build the abstract shape of a vector row.
pub fn vector_shape(gates: [bool; 11]) -> ListShape {
    let [
        list_traversal,
        cursor_stable,
        head_member,
        head_root_stable,
        premise_declared,
        opaque_control,
        label_in_loop,
        frame_writes_links,
        frame_writes_head,
        frame_indirect_call,
        frame_callee_undefined,
    ] = gates;
    ListShape {
        list_traversal,
        cursor_stable,
        head_member,
        head_root_stable,
        premise_declared,
        opaque_control,
        label_in_loop,
        frame_writes_links,
        frame_writes_head,
        frame_indirect_call,
        frame_callee_undefined,
    }
}

/// Card **W45-FB-LIST-UNLINK-CURRENT-FRAME**: the five gates admitting a
/// checked unlink-current frame in rule 48. Shared with
/// `QCore.ListLengthBound.UnlinkCurrentShape`, field for field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct UnlinkCurrentShape {
    pub safe_traversal: bool,
    pub callee_is_checked_unlink: bool,
    pub arg_is_current_node: bool,
    pub no_other_link_writes: bool,
    pub at_most_once_per_iteration: bool,
}

/// The unlink-current gate (`QCore.ListLengthBound.unlinkCurrentAdmitted`).
pub fn unlink_current_admitted(shape: &UnlinkCurrentShape) -> bool {
    shape.safe_traversal
        && shape.callee_is_checked_unlink
        && shape.arg_is_current_node
        && shape.no_other_link_writes
        && shape.at_most_once_per_iteration
}

/// One shared unlink-current vector: the five gates and the expected outcome.
pub type UnlinkCurrentVector = ([bool; 5], bool);

/// Identical to `QCore.ListLengthBound.unlinkCurrentVectors`.
pub const UNLINK_CURRENT_VECTORS: &[UnlinkCurrentVector] = &[
    ([true, true, true, true, true], true),
    ([false, true, true, true, true], false),
    ([true, false, true, true, true], false),
    ([true, true, false, true, true], false),
    ([true, true, true, false, true], false),
    ([true, true, true, true, false], false),
];

/// Build the abstract shape of an unlink-current vector row.
pub fn unlink_vector_shape(gates: [bool; 5]) -> UnlinkCurrentShape {
    let [
        safe_traversal,
        callee_is_checked_unlink,
        arg_is_current_node,
        no_other_link_writes,
        at_most_once_per_iteration,
    ] = gates;
    UnlinkCurrentShape {
        safe_traversal,
        callee_is_checked_unlink,
        arg_is_current_node,
        no_other_link_writes,
        at_most_once_per_iteration,
    }
}

/// A list-length bound for one loop.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ListBound {
    /// The declared head, `TAG.MEMBER`.
    pub list: String,
    /// The head as the loop spells it, `&R->M`.
    pub head: String,
    pub cursor: String,
    /// `plain` or `safe`.
    pub traversal: &'static str,
    /// `next` or `prev`.
    pub direction: &'static str,
    /// The bound: the list's length at loop entry.
    pub bound: String,
    /// The measure after `k` iterations.
    pub measure: String,
    /// The premise the fact rests on, as declared.
    pub premise: String,
    /// The functions whose bodies establish the frame, sorted (the loop's own
    /// body is not listed).
    pub frame_functions: Vec<String>,
    /// The read-only library functions the frame calls, sorted.
    pub frame_library: Vec<String>,
}

/// A loop's list-length outcome: a bound, or a named refusal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ListBoundFact {
    pub model_version: &'static str,
    pub bound: Option<ListBound>,
    pub refusal: Option<&'static str>,
    pub detail: Option<String>,
}

impl ListBoundFact {
    fn refused(refusal: ListRefusal, detail: String) -> Self {
        Self {
            model_version: MODEL_VERSION,
            bound: None,
            refusal: Some(refusal.code()),
            detail: Some(detail),
        }
    }
}

/// Whether a unit-defined function is a checked single-node list unlink
/// primitive (or its two-argument neighbor-relink helper).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnlinkRole {
    /// `void f(struct L *prev, struct L *next)`: body is solely
    /// `prev->next = next; next->prev = prev;` (in either order).
    PairHelper,
    /// `void f(struct L *entry)`: body is solely
    /// `entry->prev->next = entry->next; entry->next->prev = entry->prev;`
    /// (in either order), optionally followed by `entry->prev = NULL;`
    /// and/or `entry->next = NULL;`.
    DirectUnlink,
    /// `void f(struct L *entry)`: body is solely
    /// `helper(entry->prev, entry->next);` optionally followed by
    /// `entry->prev = NULL;` and/or `entry->next = NULL;`.
    DelegatesToPair(String),
}

/// What a body (or a loop's body) may do to list links: the summary the
/// frame check composes. Built for every function the unit defines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameSummary {
    /// The first write that may reach a list link, described.
    pub link_write: Option<String>,
    /// The first indirect call, described.
    pub indirect_call: Option<String>,
    /// Inline assembly, a block literal or an atomic expression.
    pub opaque: Option<String>,
    /// Direct callees, by name.
    pub callees: BTreeSet<String>,
    /// Whether this function is a checked list unlink primitive (or its
    /// pair-relink helper).
    pub unlink_role: Option<UnlinkRole>,
    /// Direct 1-arg callees invoked in a `_safe` loop body on the current
    /// cursor (or `&elem->member` bound from it), outside nested loops and
    /// switches. Resolved against `summaries` to check whether each is a
    /// checked unlink primitive.
    pub current_node_calls: BTreeSet<String>,
    /// Pairs `(a, b)` of `current_node_calls` that can both execute in a
    /// single iteration of the loop body (sequentially).
    pub sequential_current_node_pairs: BTreeSet<(String, String)>,
    /// Pointer-to-struct member fields written in this body (`field -> why`),
    /// checked against intermediate pointer fields of multi-hop heads.
    pub written_ptr_fields: BTreeMap<String, String>,
    /// Pointer-to-struct member fields whose address is taken (`&x->field`,
    /// `field -> why`), checked against intermediate pointer fields of
    /// multi-hop heads.
    pub addressed_ptr_fields: BTreeMap<String, String>,
    /// Unqualified pointer-to-struct types written through a non-member,
    /// non-variable lvalue (e.g. `*pp = ...`, `type -> why`).
    pub written_ptr_types: BTreeMap<String, String>,
}

fn kind(node: &Value) -> &str {
    node["kind"].as_str().unwrap_or("")
}

fn children(node: &Value) -> &[Value] {
    node["inner"].as_array().map_or(&[], Vec::as_slice)
}

fn spelling(node: &Value) -> &str {
    node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
        .unwrap_or_default()
}

fn bare(node: &Value) -> &Value {
    let mut node = node;
    while kind(node) == "ParenExpr" {
        match children(node).first() {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// Strip parentheses and `LValueToRValue`/`NoOp` conversions.
fn value_of(node: &Value) -> &Value {
    let mut node = bare(node);
    while kind(node) == "ImplicitCastExpr"
        && matches!(node["castKind"].as_str(), Some("LValueToRValue" | "NoOp"))
    {
        match children(node).first() {
            Some(inner) => node = bare(inner),
            None => break,
        }
    }
    node
}

/// The declaration a bare `DeclRefExpr` names.
fn named(node: &Value) -> Option<&str> {
    let node = bare(node);
    (kind(node) == "DeclRefExpr")
        .then(|| node["referencedDecl"]["id"].as_str())
        .flatten()
}

/// A type spelling without its qualifiers.
fn unqualified(spelling: &str) -> String {
    spelling
        .replace('*', " * ")
        .split_whitespace()
        .filter(|word| !matches!(*word, "const" | "volatile" | "restrict" | "_Atomic"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A list node record, `struct mk_list` or `struct cfl_list`.
pub fn list_node(spelling: &str) -> bool {
    matches!(
        unqualified(spelling).as_str(),
        "struct mk_list" | "struct cfl_list"
    )
}

/// A pointer to a list node.
fn list_pointer(spelling: &str) -> bool {
    let text = unqualified(spelling);
    text.strip_suffix('*')
        .map(str::trim_end)
        .is_some_and(list_node)
}

/// A record or union object (not a pointer, array or function).
fn record(spelling: &str) -> bool {
    let text = unqualified(spelling);
    (text.starts_with("struct ") || text.starts_with("union ")) && !text.contains(['*', '[', '('])
}

fn character(spelling: &str) -> bool {
    matches!(
        unqualified(spelling).as_str(),
        "char" | "signed char" | "unsigned char"
    )
}

/// The `struct TAG` a `struct TAG *` spelling points to.
fn pointee_tag(spelling: &str) -> Option<String> {
    let text = unqualified(spelling);
    let pointee = text.strip_suffix('*')?.trim_end();
    let tag = pointee.strip_prefix("struct ")?;
    (!tag.is_empty() && tag.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()))
        .then(|| tag.to_owned())
}

/// The `struct TAG` of a non-pointer struct spelling.
fn struct_tag(spelling: &str) -> Option<String> {
    let text = unqualified(spelling);
    let tag = text.strip_prefix("struct ")?;
    (!tag.is_empty() && tag.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()))
        .then(|| tag.to_owned())
}

/// Whether a type spelling carries a `volatile` qualifier anywhere.
fn is_volatile(spelling: &str) -> bool {
    spelling
        .replace('*', " * ")
        .split_whitespace()
        .any(|word| word == "volatile")
}

/// Whether a write to `target` may reach a list link, and why.
fn link_write(target: &Value) -> Option<String> {
    let target = bare(target);
    let ty = spelling(target);
    if kind(target) == "DeclRefExpr" {
        // A whole variable: its own storage, a list link only when it is (or
        // holds) a record.
        return record(ty).then(|| {
            format!(
                "a write to the record variable `{}` (`{ty}`)",
                target["referencedDecl"]["name"].as_str().unwrap_or("?")
            )
        });
    }
    let what = if record(ty) {
        "a record"
    } else if list_pointer(ty) {
        "a list pointer"
    } else if character(ty) {
        "a character object"
    } else {
        return None;
    };
    let field = (kind(target) == "MemberExpr")
        .then(|| target["name"].as_str())
        .flatten()
        .map(|name| format!(" `{name}`"))
        .unwrap_or_default();
    Some(format!("a write to {what}{field} (`{ty}`)"))
}

/// The name of a direct callee (through its decay cast), when the callee is
/// a function declaration.
fn direct_callee(call: &Value) -> Option<&str> {
    let mut node = bare(children(call).first()?);
    while kind(node) == "ImplicitCastExpr" {
        node = bare(children(node).first()?);
    }
    (kind(node) == "DeclRefExpr" && node["referencedDecl"]["kind"] == "FunctionDecl")
        .then(|| node["referencedDecl"]["name"].as_str())
        .flatten()
}

/// `X->field` over a list pointer, returning `X`.
fn arrow_list_member<'a>(node: &'a Value, field: &str) -> Option<&'a Value> {
    let node = bare(node);
    (kind(node) == "MemberExpr"
        && node["isArrow"] == true
        && node["name"] == field
        && list_pointer(spelling(node)))
    .then(|| children(node).first())
    .flatten()
}

/// `param->field` (as an lvalue or rvalue).
fn param_list_member(node: &Value, param_id: &str, field: &str) -> bool {
    arrow_list_member(value_of(node), field)
        .is_some_and(|base| named(value_of(base)) == Some(param_id))
}

/// `param->first->second` (as an lvalue).
fn param_nested_list_member(node: &Value, param_id: &str, first: &str, second: &str) -> bool {
    arrow_list_member(node, second).is_some_and(|base| param_list_member(base, param_id, first))
}

/// A null pointer literal (`0`, `(void *)0`, `NULL`).
fn is_null_pointer_expr(node: &Value) -> bool {
    let mut node = bare(node);
    while matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr")
        && matches!(
            node["castKind"].as_str(),
            Some("NullToPointer" | "BitCast" | "NoOp")
        )
    {
        match children(node).first() {
            Some(inner) => node = bare(inner),
            None => return false,
        }
    }
    kind(node) == "IntegerLiteral" && node["value"] == "0"
}

/// Recognise a checked single-node unlink primitive (`mk_list_del` /
/// `cfl_list_del`) or its two-argument neighbor-relink helper
/// (`__mk_list_del` / `__cfl_list_del`) from its definition in the unit.
fn detect_unlink_role(declaration: &Value, body: &Value) -> Option<UnlinkRole> {
    if kind(body) != "CompoundStmt" {
        return None;
    }
    let params: Vec<(&str, &str)> = children(declaration)
        .iter()
        .filter(|child| kind(child) == "ParmVarDecl")
        .filter_map(|param| Some((param["id"].as_str()?, spelling(param))))
        .collect();
    let stmts = children(body);
    match params.as_slice() {
        [(prev_id, prev_ty), (next_id, next_ty)] => {
            if !list_pointer(prev_ty) || unqualified(prev_ty) != unqualified(next_ty) {
                return None;
            }
            if stmts.len() != 2 {
                return None;
            }
            let mut seen_prev_next = false;
            let mut seen_next_prev = false;
            for stmt in stmts {
                if kind(stmt) != "BinaryOperator" || stmt["opcode"] != "=" {
                    return None;
                }
                let [lhs, rhs] = children(stmt) else {
                    return None;
                };
                if param_list_member(lhs, prev_id, "next") && named(value_of(rhs)) == Some(*next_id)
                {
                    seen_prev_next = true;
                } else if param_list_member(lhs, next_id, "prev")
                    && named(value_of(rhs)) == Some(*prev_id)
                {
                    seen_next_prev = true;
                } else {
                    return None;
                }
            }
            (seen_prev_next && seen_next_prev).then_some(UnlinkRole::PairHelper)
        }
        [(entry_id, entry_ty)] => {
            if !list_pointer(entry_ty) {
                return None;
            }
            let mut seen_prev_next = false;
            let mut seen_next_prev = false;
            let mut delegated: Option<String> = None;
            let mut seen_null_prev = false;
            let mut seen_null_next = false;
            for stmt in stmts {
                if kind(stmt) == "BinaryOperator" && stmt["opcode"] == "=" {
                    let [lhs, rhs] = children(stmt) else {
                        return None;
                    };
                    if param_nested_list_member(lhs, entry_id, "prev", "next")
                        && param_list_member(rhs, entry_id, "next")
                    {
                        if seen_prev_next || delegated.is_some() || seen_null_prev || seen_null_next
                        {
                            return None;
                        }
                        seen_prev_next = true;
                    } else if param_nested_list_member(lhs, entry_id, "next", "prev")
                        && param_list_member(rhs, entry_id, "prev")
                    {
                        if seen_next_prev || delegated.is_some() || seen_null_prev || seen_null_next
                        {
                            return None;
                        }
                        seen_next_prev = true;
                    } else if param_list_member(lhs, entry_id, "prev") && is_null_pointer_expr(rhs)
                    {
                        if seen_null_prev {
                            return None;
                        }
                        seen_null_prev = true;
                    } else if param_list_member(lhs, entry_id, "next") && is_null_pointer_expr(rhs)
                    {
                        if seen_null_next {
                            return None;
                        }
                        seen_null_next = true;
                    } else {
                        return None;
                    }
                } else if kind(stmt) == "CallExpr" {
                    let callee = direct_callee(stmt)?;
                    let [_, arg0, arg1] = children(stmt) else {
                        return None;
                    };
                    if delegated.is_some()
                        || seen_prev_next
                        || seen_next_prev
                        || seen_null_prev
                        || seen_null_next
                    {
                        return None;
                    }
                    if param_list_member(arg0, entry_id, "prev")
                        && param_list_member(arg1, entry_id, "next")
                    {
                        delegated = Some(callee.to_owned());
                    } else {
                        return None;
                    }
                } else {
                    return None;
                }
            }
            if seen_prev_next && seen_next_prev {
                Some(UnlinkRole::DirectUnlink)
            } else {
                delegated.map(UnlinkRole::DelegatesToPair)
            }
        }
        _ => None,
    }
}

/// Strip parentheses and pointer/value casts (`BitCast`, `NoOp`, `LValueToRValue`).
fn strip_pointer_casts(node: &Value) -> &Value {
    let mut node = bare(node);
    while matches!(kind(node), "CStyleCastExpr" | "ImplicitCastExpr")
        && matches!(
            node["castKind"].as_str(),
            Some("BitCast" | "NoOp" | "LValueToRValue")
        )
    {
        match children(node).first() {
            Some(inner) => node = bare(inner),
            None => break,
        }
    }
    node
}

fn is_c_ident(s: &str) -> bool {
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first == b'_' || first.is_ascii_alphabetic())
        && bytes.all(|b| b == b'_' || b.is_ascii_alphanumeric())
}

/// Extract the single member name from `__builtin_offsetof(type, member)`
/// using the preprocessed source text.
fn offsetof_member(offset: &Value, preprocessed: Option<&str>) -> Option<String> {
    let mut node = bare(offset);
    while kind(node) == "ImplicitCastExpr" && node["castKind"] == "IntegralCast" {
        node = bare(children(node).first()?);
    }
    if kind(node) != "OffsetOfExpr" {
        return None;
    }
    let source = preprocessed?;
    let begin = node["range"]["begin"]["offset"]
        .as_u64()
        .or_else(|| node["range"]["begin"]["spellingLoc"]["offset"].as_u64())?
        as usize;
    let end_loc = &node["range"]["end"];
    let (end_off, tok_len) = match (end_loc["offset"].as_u64(), end_loc["tokLen"].as_u64()) {
        (Some(o), Some(l)) => (o as usize, l as usize),
        _ => (
            end_loc["spellingLoc"]["offset"].as_u64()? as usize,
            end_loc["spellingLoc"]["tokLen"].as_u64()? as usize,
        ),
    };
    let text = source.get(begin..end_off.checked_add(tok_len)?)?.trim();
    let inner = text
        .strip_prefix("__builtin_offsetof")?
        .trim()
        .strip_prefix('(')?
        .strip_suffix(')')?;
    let (_, member) = inner.split_once(',')?;
    let member = member.trim();
    is_c_ident(member).then(|| member.to_owned())
}

/// Extract `member` from `const typeof (((struct T *)0)->member) *`.
fn typeof_member(qual_type: &str) -> Option<String> {
    let after_arrow = qual_type.split_once("->")?.1;
    let member = after_arrow.split_once(')')?.0.trim();
    is_c_ident(member).then(|| member.to_owned())
}

/// Recognise `container_of(cursor_id, struct T, member)` /
/// `mk_list_entry(cursor_id, struct T, member)`, returning
/// `(unqualified pointer type, member name)`.
fn container_of_cursor(
    expr: &Value,
    cursor_id: &str,
    preprocessed: Option<&str>,
) -> Option<(String, String)> {
    let expr = bare(expr);
    if kind(expr) == "StmtExpr" {
        let [compound] = children(expr) else {
            return None;
        };
        if kind(compound) != "CompoundStmt" {
            return None;
        }
        let [decl_stmt, result] = children(compound) else {
            return None;
        };
        if kind(decl_stmt) != "DeclStmt" {
            return None;
        }
        let [mptr_decl] = children(decl_stmt) else {
            return None;
        };
        if kind(mptr_decl) != "VarDecl" || mptr_decl["init"] != "c" {
            return None;
        }
        let [init_expr] = children(mptr_decl) else {
            return None;
        };
        if named(value_of(init_expr)) != Some(cursor_id) {
            return None;
        }
        let mptr_id = mptr_decl["id"].as_str()?;
        let cast = bare(result);
        if kind(cast) != "CStyleCastExpr" || cast["castKind"] != "BitCast" {
            return None;
        }
        pointee_tag(spelling(cast))?;
        let [diff] = children(cast) else {
            return None;
        };
        let diff = bare(diff);
        if kind(diff) != "BinaryOperator" || diff["opcode"] != "-" {
            return None;
        }
        let [base, offset] = children(diff) else {
            return None;
        };
        if named(strip_pointer_casts(base)) != Some(mptr_id) {
            return None;
        }
        let mut off_check = bare(offset);
        while kind(off_check) == "ImplicitCastExpr" && off_check["castKind"] == "IntegralCast" {
            off_check = bare(children(off_check).first()?);
        }
        if kind(off_check) != "OffsetOfExpr" {
            return None;
        }
        let from_offset = offsetof_member(offset, preprocessed);
        let from_typeof = mptr_decl["type"]["qualType"]
            .as_str()
            .and_then(typeof_member);
        let member = match (from_offset, from_typeof) {
            (Some(a), Some(b)) if a == b => a,
            (Some(_), Some(_)) => return None,
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => return None,
        };
        return Some((unqualified(spelling(cast)), member));
    }
    if kind(expr) == "CStyleCastExpr" && expr["castKind"] == "BitCast" {
        pointee_tag(spelling(expr))?;
        let [diff] = children(expr) else {
            return None;
        };
        let diff = bare(diff);
        if kind(diff) != "BinaryOperator" || diff["opcode"] != "-" {
            return None;
        }
        let [base, offset] = children(diff) else {
            return None;
        };
        if named(strip_pointer_casts(base)) != Some(cursor_id) {
            return None;
        }
        let member = offsetof_member(offset, preprocessed)?;
        return Some((unqualified(spelling(expr)), member));
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ElemBinding {
    pointer_type: String,
    member: String,
}

struct SafeLoopScanner<'a> {
    cursor_id: &'a str,
    cursor_ids: &'a [String],
    eligible_locals: &'a BTreeSet<String>,
    preprocessed: Option<&'a str>,
    summary: FrameSummary,
}

impl<'a> SafeLoopScanner<'a> {
    fn record_sequential_pairs(&mut self, earlier: &BTreeSet<String>, later: &BTreeSet<String>) {
        for a in earlier {
            for b in later {
                self.summary
                    .sequential_current_node_pairs
                    .insert((a.clone(), b.clone()));
            }
        }
    }

    fn kill_written_vars(node: &Value, bindings: &mut BTreeMap<String, ElemBinding>) {
        match kind(node) {
            "BinaryOperator" if node["opcode"] == "=" => {
                if let Some(id) = children(node).first().and_then(named) {
                    bindings.remove(id);
                }
            }
            "CompoundAssignOperator" => {
                if let Some(id) = children(node).first().and_then(named) {
                    bindings.remove(id);
                }
            }
            "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--")) => {
                if let Some(id) = children(node).first().and_then(named) {
                    bindings.remove(id);
                }
            }
            _ => {}
        }
        for child in children(node) {
            Self::kill_written_vars(child, bindings);
        }
    }

    fn is_current_node_arg(&self, arg: &Value, bindings: &BTreeMap<String, ElemBinding>) -> bool {
        if named(value_of(arg)) == Some(self.cursor_id) {
            return true;
        }
        let arg = bare(arg);
        if kind(arg) != "UnaryOperator" || arg["opcode"] != "&" {
            return false;
        }
        let Some(member_expr) = children(arg).first().map(bare) else {
            return false;
        };
        if kind(member_expr) != "MemberExpr"
            || member_expr["isArrow"] != true
            || !list_node(spelling(member_expr))
        {
            return false;
        }
        let Some(member_name) = member_expr["name"].as_str() else {
            return false;
        };
        let Some(base) = children(member_expr).first().map(value_of) else {
            return false;
        };
        let Some(elem_id) = named(base) else {
            return false;
        };
        bindings.get(elem_id).is_some_and(|binding| {
            binding.member == member_name && unqualified(spelling(base)) == binding.pointer_type
        })
    }

    fn walk(
        &mut self,
        node: &Value,
        bindings: &mut BTreeMap<String, ElemBinding>,
        in_nested_loop: bool,
    ) -> BTreeSet<String> {
        match kind(node) {
            "CompoundStmt" => {
                let mut seen = BTreeSet::new();
                for stmt in children(node) {
                    let cur = self.walk(stmt, bindings, in_nested_loop);
                    self.record_sequential_pairs(&seen, &cur);
                    seen.extend(cur);
                }
                seen
            }
            "DeclStmt" => {
                let mut seen = BTreeSet::new();
                for decl in children(node) {
                    if kind(decl) == "VarDecl"
                        && decl["init"] == "c"
                        && let Some(init) = children(decl).last()
                    {
                        if let Some((pointer_type, member)) =
                            container_of_cursor(init, self.cursor_id, self.preprocessed)
                            && let Some(var_id) = decl["id"].as_str()
                            && !self.cursor_ids.iter().any(|c| c == var_id)
                            && self.eligible_locals.contains(var_id)
                            && unqualified(spelling(decl)) == pointer_type
                        {
                            self.summary.scan(init);
                            bindings.insert(
                                var_id.to_owned(),
                                ElemBinding {
                                    pointer_type,
                                    member,
                                },
                            );
                        } else {
                            let cur = self.walk(init, bindings, in_nested_loop);
                            self.record_sequential_pairs(&seen, &cur);
                            seen.extend(cur);
                            if let Some(var_id) = decl["id"].as_str() {
                                bindings.remove(var_id);
                            }
                        }
                    }
                }
                seen
            }
            "IfStmt" if node["hasVar"] != true && node["hasInit"] != true => {
                let parts = children(node);
                if parts.len() >= 2 {
                    let cond_seen = self.walk(&parts[0], bindings, in_nested_loop);
                    let mut then_bindings = bindings.clone();
                    let mut else_bindings = bindings.clone();
                    let then_seen = self.walk(&parts[1], &mut then_bindings, in_nested_loop);
                    let else_seen = if node["hasElse"] == true && parts.len() >= 3 {
                        self.walk(&parts[2], &mut else_bindings, in_nested_loop)
                    } else {
                        BTreeSet::new()
                    };
                    let mut branch_seen = then_seen;
                    branch_seen.extend(else_seen);
                    self.record_sequential_pairs(&cond_seen, &branch_seen);
                    bindings.retain(|k, v| {
                        then_bindings.get(k) == Some(v) && else_bindings.get(k) == Some(v)
                    });
                    let mut all = cond_seen;
                    all.extend(branch_seen);
                    all
                } else {
                    Self::kill_written_vars(node, bindings);
                    self.summary.scan(node);
                    BTreeSet::new()
                }
            }
            "ForStmt" | "WhileStmt" | "DoStmt" | "SwitchStmt" => {
                Self::kill_written_vars(node, bindings);
                for child in children(node) {
                    self.walk(child, bindings, true);
                }
                BTreeSet::new()
            }
            "BinaryOperator" if node["opcode"] == "=" => {
                let parts = children(node);
                if let [lhs, rhs] = parts
                    && let Some(lhs_id) = named(lhs)
                    && let Some((pointer_type, member)) =
                        container_of_cursor(rhs, self.cursor_id, self.preprocessed)
                    && !self.cursor_ids.iter().any(|c| c == lhs_id)
                    && self.eligible_locals.contains(lhs_id)
                    && unqualified(spelling(lhs)) == pointer_type
                {
                    self.summary.scan(rhs);
                    bindings.insert(
                        lhs_id.to_owned(),
                        ElemBinding {
                            pointer_type,
                            member,
                        },
                    );
                    return BTreeSet::new();
                }
                let mut seen = BTreeSet::new();
                if let [lhs, rhs] = parts {
                    let rhs_seen = self.walk(rhs, bindings, in_nested_loop);
                    let lhs_seen = self.walk(lhs, bindings, in_nested_loop);
                    self.record_sequential_pairs(&rhs_seen, &lhs_seen);
                    seen.extend(rhs_seen);
                    seen.extend(lhs_seen);
                    self.summary.write(Some(lhs));
                    if let Some(lhs_id) = named(lhs) {
                        bindings.remove(lhs_id);
                    }
                } else {
                    self.summary.write(parts.first());
                    for child in parts {
                        let cur = self.walk(child, bindings, in_nested_loop);
                        self.record_sequential_pairs(&seen, &cur);
                        seen.extend(cur);
                    }
                }
                seen
            }
            "CompoundAssignOperator" => {
                let mut seen = BTreeSet::new();
                for child in children(node) {
                    let cur = self.walk(child, bindings, in_nested_loop);
                    self.record_sequential_pairs(&seen, &cur);
                    seen.extend(cur);
                }
                self.summary.write(children(node).first());
                if let Some(id) = children(node).first().and_then(named) {
                    bindings.remove(id);
                }
                seen
            }
            "UnaryOperator" if node["opcode"] == "&" => {
                self.summary.address_of(children(node).first());
                let mut seen = BTreeSet::new();
                for child in children(node) {
                    let cur = self.walk(child, bindings, in_nested_loop);
                    self.record_sequential_pairs(&seen, &cur);
                    seen.extend(cur);
                }
                seen
            }
            "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--")) => {
                let mut seen = BTreeSet::new();
                for child in children(node) {
                    let cur = self.walk(child, bindings, in_nested_loop);
                    self.record_sequential_pairs(&seen, &cur);
                    seen.extend(cur);
                }
                self.summary.write(children(node).first());
                if let Some(id) = children(node).first().and_then(named) {
                    bindings.remove(id);
                }
                seen
            }
            "CallExpr" => {
                let parts = children(node);
                let mut seen = BTreeSet::new();
                for arg in parts.iter().skip(1) {
                    let cur = self.walk(arg, bindings, in_nested_loop);
                    self.record_sequential_pairs(&seen, &cur);
                    seen.extend(cur);
                }
                if !in_nested_loop
                    && parts.len() == 2
                    && let Some(callee) = direct_callee(node)
                    && self.is_current_node_arg(&parts[1], bindings)
                {
                    let name = callee.to_owned();
                    let one = BTreeSet::from([name.clone()]);
                    self.record_sequential_pairs(&seen, &one);
                    self.summary.current_node_calls.insert(name.clone());
                    seen.insert(name);
                } else {
                    match direct_callee(node) {
                        Some(name) => {
                            self.summary.callees.insert(name.to_owned());
                        }
                        None => {
                            self.summary.indirect_call.get_or_insert_with(|| {
                                format!("an indirect call (`{}`)", spelling(node))
                            });
                        }
                    }
                    if let Some(callee_expr) = parts.first() {
                        let cur = self.walk(callee_expr, bindings, in_nested_loop);
                        self.record_sequential_pairs(&seen, &cur);
                        seen.extend(cur);
                    }
                }
                seen
            }
            "GCCAsmStmt" | "MSAsmStmt" => {
                self.summary
                    .opaque
                    .get_or_insert_with(|| "inline assembly".into());
                BTreeSet::new()
            }
            "BlockExpr" => {
                self.summary
                    .opaque
                    .get_or_insert_with(|| "a block literal".into());
                BTreeSet::new()
            }
            "AtomicExpr" => {
                self.summary
                    .opaque
                    .get_or_insert_with(|| "an atomic expression".into());
                BTreeSet::new()
            }
            _ => {
                let mut seen = BTreeSet::new();
                for child in children(node) {
                    let cur = self.walk(child, bindings, in_nested_loop);
                    self.record_sequential_pairs(&seen, &cur);
                    seen.extend(cur);
                }
                seen
            }
        }
    }
}

impl FrameSummary {
    /// Summarise a body (a function's, or a loop's).
    pub fn of(node: &Value) -> Self {
        let mut summary = Self::default();
        summary.scan(node);
        summary
    }

    /// Summarise a unit-defined function, also detecting whether it is a
    /// checked single-node unlink primitive (or its pair-relink helper).
    pub fn of_function(declaration: &Value, body: &Value) -> Self {
        let mut summary = Self::of(body);
        summary.unlink_role = detect_unlink_role(declaration, body);
        summary
    }

    /// Summarise a `_safe` traversal's loop body, recognising checked
    /// unlink-current calls on `cursor_id` or `&elem->member` bound from it.
    pub fn of_safe_loop(
        body: &Value,
        cursor_id: &str,
        cursor_ids: &[String],
        eligible_locals: &BTreeSet<String>,
        preprocessed: Option<&str>,
    ) -> Self {
        let mut scanner = SafeLoopScanner {
            cursor_id,
            cursor_ids,
            eligible_locals,
            preprocessed,
            summary: Self::default(),
        };
        let mut bindings = BTreeMap::new();
        scanner.walk(body, &mut bindings, false);
        scanner.summary
    }

    fn scan(&mut self, node: &Value) {
        match kind(node) {
            "CallExpr" => match direct_callee(node) {
                Some(name) => {
                    self.callees.insert(name.to_owned());
                }
                None => {
                    self.indirect_call
                        .get_or_insert_with(|| format!("an indirect call (`{}`)", spelling(node)));
                }
            },
            "BinaryOperator" if node["opcode"] == "=" => self.write(children(node).first()),
            "CompoundAssignOperator" => self.write(children(node).first()),
            "UnaryOperator" if node["opcode"] == "&" => {
                self.address_of(children(node).first());
            }
            "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--")) => {
                self.write(children(node).first());
            }
            "GCCAsmStmt" | "MSAsmStmt" => {
                self.opaque.get_or_insert_with(|| "inline assembly".into());
            }
            "BlockExpr" => {
                self.opaque.get_or_insert_with(|| "a block literal".into());
            }
            "AtomicExpr" => {
                self.opaque
                    .get_or_insert_with(|| "an atomic expression".into());
            }
            _ => {}
        }
        for child in children(node) {
            self.scan(child);
        }
    }

    fn write(&mut self, target: Option<&Value>) {
        if self.link_write.is_none()
            && let Some(why) = target.and_then(link_write)
        {
            self.link_write = Some(why);
        }
        let Some(target) = target.map(bare) else {
            return;
        };
        let ty = spelling(target);
        if pointee_tag(ty).is_none() {
            return;
        }
        match kind(target) {
            "DeclRefExpr" => {}
            "MemberExpr" => {
                if let Some(field) = target["name"].as_str() {
                    self.written_ptr_fields
                        .entry(field.to_owned())
                        .or_insert_with(|| format!("a write to pointer field `{field}` (`{ty}`)"));
                }
            }
            _ => {
                self.written_ptr_types
                    .entry(unqualified(ty))
                    .or_insert_with(|| format!("an indirect write to a pointer of type `{ty}`"));
            }
        }
    }

    fn address_of(&mut self, target: Option<&Value>) {
        let Some(target) = target.map(bare) else {
            return;
        };
        if kind(target) != "MemberExpr" {
            return;
        }
        let ty = spelling(target);
        if pointee_tag(ty).is_none() {
            return;
        }
        if let Some(field) = target["name"].as_str() {
            self.addressed_ptr_fields
                .entry(field.to_owned())
                .or_insert_with(|| {
                    format!("taking the address of pointer field `{field}` (`{ty}`)")
                });
        }
    }
}

/// An intermediate pointer field dereferenced along a multi-hop head chain
/// `&R->F1->...->M`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntermediatePointer {
    pub owner_tag: String,
    pub field: String,
    pub pointer_type: String,
}

/// The recognised header of a list traversal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub cursor: String,
    pub cursor_ids: Vec<String>,
    pub safe: bool,
    pub direction: &'static str,
    /// The parsed head member chain, or `None` when the head is not a valid
    /// member chain `&R->...->M`.
    pub head: Option<Head>,
    /// The head as spelled, for a refusal's detail.
    pub head_text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub root_id: String,
    pub root: String,
    pub tag: String,
    pub member: String,
    /// Member hops from `root` to `member` (inclusive), each `(is_arrow, field)`.
    pub steps: Vec<(bool, String)>,
    /// Intermediate pointer fields dereferenced along the chain (empty for `&R->M`).
    pub intermediates: Vec<IntermediatePointer>,
}

impl Head {
    pub fn spelling(&self) -> String {
        let mut out = format!("&{}", self.root);
        for (is_arrow, field) in &self.steps {
            out.push_str(if *is_arrow { "->" } else { "." });
            out.push_str(field);
        }
        out
    }
}

/// `&R->M` or a multi-hop member chain `&R->F1->...->M` (including embedded
/// `.` struct hops) with `R` a declaration reference, no `volatile`
/// intermediate hop, and `M` a list node member of `struct TAG`.
fn head_of(node: &Value) -> Result<Head, String> {
    let node = bare(node);
    let term = (kind(node) == "UnaryOperator" && node["opcode"] == "&")
        .then(|| children(node).first().map(bare))
        .flatten()
        .filter(|member| kind(member) == "MemberExpr" && list_node(spelling(member)));
    let Some(term) = term else {
        return Err(head_text(node));
    };
    let (Some(term_base), Some(term_name)) =
        (children(term).first().map(value_of), term["name"].as_str())
    else {
        return Err(head_text(node));
    };
    let term_arrow = term["isArrow"] == true;
    let term_tag = if term_arrow {
        pointee_tag(spelling(term_base))
    } else {
        struct_tag(spelling(term_base))
    };
    let Some(tag) = term_tag else {
        return Err(head_text(node));
    };
    let mut steps = vec![(term_arrow, term_name.to_owned())];
    let mut intermediates = Vec::new();
    let mut cur = term_base;
    let mut need_pointer = term_arrow;
    while kind(cur) == "MemberExpr" {
        let Some(field) = cur["name"].as_str() else {
            return Err(head_text(node));
        };
        let cur_ty = spelling(cur);
        if is_volatile(cur_ty) {
            return Err(head_text(node));
        }
        let is_arrow = cur["isArrow"] == true;
        let Some(next_base) = children(cur).first().map(value_of) else {
            return Err(head_text(node));
        };
        let owner_tag = if is_arrow {
            pointee_tag(spelling(next_base))
        } else {
            struct_tag(spelling(next_base))
        };
        let Some(owner_tag) = owner_tag else {
            return Err(head_text(node));
        };
        if need_pointer {
            if pointee_tag(cur_ty).is_none() {
                return Err(head_text(node));
            }
            intermediates.push(IntermediatePointer {
                owner_tag,
                field: field.to_owned(),
                pointer_type: unqualified(cur_ty),
            });
        } else if struct_tag(cur_ty).is_none() {
            return Err(head_text(node));
        }
        steps.push((is_arrow, field.to_owned()));
        cur = next_base;
        need_pointer = is_arrow;
    }
    let Some(root_id) = named(cur) else {
        return Err(head_text(node));
    };
    let root_ok = if need_pointer {
        pointee_tag(spelling(cur)).is_some()
    } else {
        struct_tag(spelling(cur)).is_some()
    };
    if !root_ok {
        return Err(head_text(node));
    }
    steps.reverse();
    intermediates.reverse();
    Ok(Head {
        root_id: root_id.to_owned(),
        root: cur["referencedDecl"]["name"]
            .as_str()
            .unwrap_or("?")
            .to_owned(),
        tag,
        member: term_name.to_owned(),
        steps,
        intermediates,
    })
}

/// A short spelling of a head expression, for details.
fn head_text(node: &Value) -> String {
    let node = value_of(node);
    match kind(node) {
        "DeclRefExpr" => node["referencedDecl"]["name"]
            .as_str()
            .unwrap_or("?")
            .to_owned(),
        "UnaryOperator" if node["opcode"] == "&" => format!(
            "&{}",
            children(node).first().map(head_text).unwrap_or_default()
        ),
        "MemberExpr" => format!(
            "{}{}{}",
            children(node).first().map(head_text).unwrap_or_default(),
            if node["isArrow"] == true { "->" } else { "." },
            node["name"].as_str().unwrap_or("?")
        ),
        other => format!("<{other}>"),
    }
}

/// `C = (H)->D`: the cursor's id, the head node and the direction.
fn first_step(node: &Value) -> Option<(&str, &Value, &'static str)> {
    let node = bare(node);
    if kind(node) != "BinaryOperator" || node["opcode"] != "=" {
        return None;
    }
    let [target, value] = children(node) else {
        return None;
    };
    let cursor = named(target)?;
    let read = value_of(value);
    let direction = direction(read)?;
    let head = children(read).first()?;
    Some((cursor, head, direction))
}

/// `X->next` or `X->prev` over a list node pointer.
fn direction(read: &Value) -> Option<&'static str> {
    if kind(read) != "MemberExpr" || read["isArrow"] != true || !list_pointer(spelling(read)) {
        return None;
    }
    match read["name"].as_str()? {
        "next" => Some("next"),
        "prev" => Some("prev"),
        _ => None,
    }
}

/// `A = B->D` with `A`, `B` named: `(A, B, D)`.
fn successor(node: &Value) -> Option<(&str, &str, &'static str)> {
    let node = bare(node);
    if kind(node) != "BinaryOperator" || node["opcode"] != "=" {
        return None;
    }
    let [target, value] = children(node) else {
        return None;
    };
    let read = value_of(value);
    let direction = direction(read)?;
    Some((
        named(target)?,
        named(value_of(children(read).first()?))?,
        direction,
    ))
}

/// `A = B` with both named.
fn copy(node: &Value) -> Option<(&str, &str)> {
    let node = bare(node);
    if kind(node) != "BinaryOperator" || node["opcode"] != "=" {
        return None;
    }
    let [target, value] = children(node) else {
        return None;
    };
    Some((named(target)?, named(value_of(value))?))
}

fn comma(node: &Value) -> Option<(&Value, &Value)> {
    let node = bare(node);
    if kind(node) != "BinaryOperator" || node["opcode"] != "," {
        return None;
    }
    let [left, right] = children(node) else {
        return None;
    };
    Some((left, right))
}

/// Recognise rule 5l's header family on a `ForStmt`'s init, condition and
/// step. `None` when the loop is not one.
pub fn header(init: &Value, condition: &Value, step: &Value) -> Option<Header> {
    // The init: `C = (H)->D` or `C = (H)->D, N = C->D`.
    let (cursor, head_node, dir, saved) = match comma(init) {
        Some((first, second)) => {
            let (cursor, head, dir) = first_step(first)?;
            let (saved, from, dir2) = successor(second)?;
            (from == cursor && dir2 == dir && saved != cursor).then_some(())?;
            (cursor, head, dir, Some(saved))
        }
        None => {
            let (cursor, head, dir) = first_step(init)?;
            (cursor, head, dir, None)
        }
    };
    // The condition: `C != (H)`, the same head.
    let condition = bare(condition);
    if kind(condition) != "BinaryOperator" || condition["opcode"] != "!=" {
        return None;
    }
    let [left, right] = children(condition) else {
        return None;
    };
    if named(value_of(left)) != Some(cursor) {
        return None;
    }
    let head = head_of(head_node);
    let other = head_of(right);
    match (&head, &other) {
        (Ok(a), Ok(b)) if a == b => {}
        (Err(a), Err(b)) if a == b => {}
        _ => return None,
    }
    // The step: `C = C->D`, or `C = N, N = C->D`.
    match saved {
        None => {
            let (target, from, dir2) = successor(step)?;
            (target == cursor && from == cursor && dir2 == dir).then_some(())?;
        }
        Some(saved) => {
            let (first, second) = comma(step)?;
            let (target, from) = copy(first)?;
            let (target2, from2, dir2) = successor(second)?;
            (target == cursor
                && from == saved
                && target2 == saved
                && from2 == cursor
                && dir2 == dir)
                .then_some(())?;
        }
    }
    let cursor_name = bare(init);
    let cursor_name = match comma(cursor_name) {
        Some((first, _)) => first,
        None => cursor_name,
    };
    let cursor_name = children(bare(cursor_name))
        .first()
        .map(|target| {
            bare(target)["referencedDecl"]["name"]
                .as_str()
                .unwrap_or("?")
        })
        .unwrap_or("?")
        .to_owned();
    let mut cursor_ids = vec![cursor.to_owned()];
    cursor_ids.extend(saved.map(str::to_owned));
    Some(Header {
        cursor: cursor_name,
        cursor_ids,
        safe: saved.is_some(),
        direction: dir,
        head_text: match &head {
            Ok(head) => head.spelling(),
            Err(text) => text.clone(),
        },
        head: head.ok(),
    })
}

/// A loop waiting for the unit's frame summaries: everything decided locally,
/// and the loop body's own frame.
#[derive(Clone, Debug)]
pub struct PendingList {
    pub shape: ListShape,
    pub header: Option<Header>,
    pub local: FrameSummary,
    /// The detail of a locally decided refusal.
    pub detail: Option<String>,
}

/// The outcome of composing a frame from the unit's summaries.
struct Frame {
    functions: Vec<String>,
    library: Vec<String>,
    link_write: Option<String>,
    head_write: Option<String>,
    indirect_call: Option<String>,
    opaque: Option<String>,
    undefined: Option<String>,
}

fn head_chain_write(
    summary: &FrameSummary,
    where_in: &str,
    intermediates: &[IntermediatePointer],
) -> Option<String> {
    for hop in intermediates {
        if let Some(why) = summary.written_ptr_fields.get(&hop.field) {
            return Some(format!("{why} {where_in}"));
        }
        if let Some(why) = summary.addressed_ptr_fields.get(&hop.field) {
            return Some(format!("{why} {where_in}"));
        }
        if let Some(why) = summary.written_ptr_types.get(&hop.pointer_type) {
            return Some(format!("{why} {where_in}"));
        }
    }
    None
}

fn is_checked_unlink_primitive(callee: &str, summaries: &BTreeMap<String, FrameSummary>) -> bool {
    match summaries
        .get(callee)
        .and_then(|summary| summary.unlink_role.as_ref())
    {
        Some(UnlinkRole::DirectUnlink) => true,
        Some(UnlinkRole::DelegatesToPair(helper)) => matches!(
            summaries
                .get(helper)
                .and_then(|summary| summary.unlink_role.as_ref()),
            Some(UnlinkRole::PairHelper)
        ),
        _ => false,
    }
}

/// Card **W45-FB-LIST-EXTERNAL-CALLEE-FRAMES**: the cross-unit export status
/// of an external callee's frame summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalFrameEntry {
    /// Uniquely defined with strong external linkage in one defining unit.
    Unique(FrameSummary),
    /// Refused fail-closed because the definition is interposable (`weak`,
    /// `alias`, `ifunc`, `weakref`, `gnu_inline`, inline-only, etc.).
    Interposable(String),
    /// Refused fail-closed because multiple units define the same external
    /// symbol.
    Ambiguous(String),
}

/// Cross-unit frame summaries exported from callee defining units (card
/// **W45-FB-LIST-EXTERNAL-CALLEE-FRAMES**), keyed by external callee name.
///
/// Internal (`static`) functions are never exported. Weak, alias, ifunc,
/// inline-only, or duplicate conflicting definitions across units are marked
/// as refused (`Interposable` / `Ambiguous`) so composition fails closed with
/// `frame-callee-undefined`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExternalFrameSummaries {
    entries: BTreeMap<String, ExternalFrameEntry>,
}

#[derive(Default)]
struct ExportDeclState {
    internal: bool,
    inline: bool,
    exported_inline: bool,
    interposable: Option<String>,
    summary: Option<FrameSummary>,
    duplicate_in_unit: bool,
}

fn interposable_attr_reason(attr_kind: &str) -> Option<&'static str> {
    match attr_kind {
        "WeakAttr" => Some("weak"),
        "GNUInlineAttr" => Some("gnu_inline"),
        "AliasAttr" => Some("alias"),
        "IFuncAttr" => Some("ifunc"),
        "WeakRefAttr" => Some("weakref"),
        "CommonAttr" => Some("common"),
        "AsmLabelAttr" => Some("asm-label"),
        "CPUDispatchAttr" | "CPUSpecificAttr" | "TargetClonesAttr" => Some("multiversion"),
        _ => None,
    }
}

fn fold_internal_callees(
    summary: &mut FrameSummary,
    internal_summaries: &BTreeMap<String, FrameSummary>,
) {
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    let mut remaining_callees = BTreeSet::new();
    for callee in std::mem::take(&mut summary.callees) {
        if internal_summaries.contains_key(&callee) {
            queue.push_back(callee);
        } else {
            remaining_callees.insert(callee);
        }
    }
    while let Some(callee) = queue.pop_front() {
        if !visited.insert(callee.clone()) {
            continue;
        }
        let Some(helper) = internal_summaries.get(&callee) else {
            continue;
        };
        if summary.link_write.is_none() {
            summary.link_write = helper
                .link_write
                .as_ref()
                .map(|w| format!("{w} in `{callee}`"));
        }
        if summary.indirect_call.is_none() {
            summary.indirect_call = helper
                .indirect_call
                .as_ref()
                .map(|w| format!("{w} in `{callee}`"));
        }
        if summary.opaque.is_none() {
            summary.opaque = helper
                .opaque
                .as_ref()
                .map(|w| format!("{w} in `{callee}`"));
        }
        for (field, why) in &helper.written_ptr_fields {
            summary
                .written_ptr_fields
                .entry(field.clone())
                .or_insert_with(|| format!("{why} in `{callee}`"));
        }
        for (field, why) in &helper.addressed_ptr_fields {
            summary
                .addressed_ptr_fields
                .entry(field.clone())
                .or_insert_with(|| format!("{why} in `{callee}`"));
        }
        for (ty, why) in &helper.written_ptr_types {
            summary
                .written_ptr_types
                .entry(ty.clone())
                .or_insert_with(|| format!("{why} in `{callee}`"));
        }
        for next in &helper.callees {
            if internal_summaries.contains_key(next) {
                queue.push_back(next.clone());
            } else {
                remaining_callees.insert(next.clone());
            }
        }
    }
    summary.callees = remaining_callees;
}

impl ExternalFrameSummaries {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &BTreeMap<String, ExternalFrameEntry> {
        &self.entries
    }

    pub fn get(&self, callee: &str) -> Option<&ExternalFrameEntry> {
        self.entries.get(callee)
    }

    /// Record a uniquely defined external callee summary; if `name` is already
    /// present, mark it `Ambiguous` fail-closed.
    pub fn insert_unique(&mut self, name: String, summary: FrameSummary) {
        match self.entries.get_mut(&name) {
            None => {
                self.entries
                    .insert(name, ExternalFrameEntry::Unique(summary));
            }
            Some(existing) => {
                *existing = ExternalFrameEntry::Ambiguous(format!(
                    "`{name}` is defined in multiple external units"
                ));
            }
        }
    }

    /// Record an interposable external callee definition; if `name` is already
    /// present, mark it `Ambiguous` fail-closed.
    pub fn insert_interposable(&mut self, name: String, reason: String) {
        match self.entries.get_mut(&name) {
            None => {
                self.entries
                    .insert(name, ExternalFrameEntry::Interposable(reason));
            }
            Some(existing) => {
                *existing = ExternalFrameEntry::Ambiguous(format!(
                    "`{name}` is defined in multiple external units"
                ));
            }
        }
    }

    /// Merge another unit's exported summaries into `self`, marking any symbol
    /// defined in both as `Ambiguous` fail-closed.
    pub fn merge(&mut self, other: &Self) {
        for (name, entry) in &other.entries {
            match self.entries.get_mut(name) {
                None => {
                    self.entries.insert(name.clone(), entry.clone());
                }
                Some(existing) => {
                    *existing = ExternalFrameEntry::Ambiguous(format!(
                        "`{name}` is defined in multiple external units"
                    ));
                }
            }
        }
    }

    /// Extract exportable external frame summaries from a Clang JSON AST of
    /// one translation unit.
    pub fn from_ast(ast: &Value) -> Self {
        let mut decls: BTreeMap<String, ExportDeclState> = BTreeMap::new();
        for declaration in children(ast) {
            if kind(declaration) != "FunctionDecl" {
                continue;
            }
            let Some(name) = declaration["name"].as_str() else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let storage = declaration["storageClass"].as_str().unwrap_or_default();
            let is_inline = declaration["inline"] == true;
            let state = decls.entry(name.to_owned()).or_default();
            state.internal |= storage == "static";
            state.inline |= is_inline;
            state.exported_inline |= !is_inline || storage == "extern";
            for child in children(declaration) {
                if let Some(reason) = interposable_attr_reason(kind(child)) {
                    state
                        .interposable
                        .get_or_insert_with(|| reason.to_owned());
                }
            }
            if let Some(body) = children(declaration)
                .iter()
                .find(|node| kind(node) == "CompoundStmt")
            {
                if state.summary.is_some() {
                    state.duplicate_in_unit = true;
                } else {
                    state.summary = Some(FrameSummary::of_function(declaration, body));
                }
            }
        }

        let mut internal_summaries = BTreeMap::new();
        for (name, state) in &decls {
            if state.internal
                && !state.duplicate_in_unit
                && state.interposable.is_none()
                && let Some(summary) = &state.summary
            {
                internal_summaries.insert(name.clone(), summary.clone());
            }
        }

        let mut exported = Self::new();
        for (name, state) in decls {
            let Some(mut summary) = state.summary else {
                continue;
            };
            if state.internal {
                continue;
            }
            if state.duplicate_in_unit {
                exported.entries.insert(
                    name.clone(),
                    ExternalFrameEntry::Ambiguous(format!(
                        "`{name}` has multiple definitions in its defining unit"
                    )),
                );
            } else if let Some(reason) = state.interposable {
                exported.entries.insert(
                    name.clone(),
                    ExternalFrameEntry::Interposable(format!(
                        "`{name}` has an interposable external definition ({reason})"
                    )),
                );
            } else if state.inline && !state.exported_inline {
                exported.entries.insert(
                    name.clone(),
                    ExternalFrameEntry::Interposable(format!(
                        "`{name}` is an inline-only definition without external emission"
                    )),
                );
            } else {
                fold_internal_callees(&mut summary, &internal_summaries);
                exported
                    .entries
                    .insert(name, ExternalFrameEntry::Unique(summary));
            }
        }
        exported
    }
}

/// Extract exportable external frame summaries from a preprocessed C11
/// translation unit (card **W45-FB-LIST-EXTERNAL-CALLEE-FRAMES**).
pub fn extract_frame_summaries_preprocessed(
    preprocessed: &str,
    unit: &C11TranslationUnit<'_>,
) -> Result<ExternalFrameSummaries, String> {
    let ast = crate::typed_c_ast::translation_unit_ast(preprocessed, unit)?;
    Ok(ExternalFrameSummaries::from_ast(&ast))
}

/// Extract exportable external frame summaries from a C11 translation unit
/// source (card **W45-FB-LIST-EXTERNAL-CALLEE-FRAMES**).
pub fn extract_frame_summaries_c11(
    unit: &C11TranslationUnit<'_>,
) -> Result<ExternalFrameSummaries, String> {
    let preprocessed =
        crate::legacy_c::validate_unrestricted_c11(unit).map_err(|e| format!("{e:?}"))?;
    extract_frame_summaries_preprocessed(&preprocessed, unit)
}

fn compose(
    local: &FrameSummary,
    summaries: &BTreeMap<String, FrameSummary>,
    library: &ReadOnlyLibrary,
    safe_traversal: bool,
    intermediates: &[IntermediatePointer],
) -> Frame {
    compose_with_external_frames(
        local,
        summaries,
        library,
        safe_traversal,
        intermediates,
        &ExternalFrameSummaries::default(),
    )
}

fn compose_with_external_frames(
    local: &FrameSummary,
    summaries: &BTreeMap<String, FrameSummary>,
    library: &ReadOnlyLibrary,
    safe_traversal: bool,
    intermediates: &[IntermediatePointer],
    external_summaries: &ExternalFrameSummaries,
) -> Frame {
    let mut frame = Frame {
        functions: Vec::new(),
        library: Vec::new(),
        link_write: local.link_write.clone().map(|w| format!("{w} in the loop")),
        head_write: head_chain_write(local, "in the loop", intermediates),
        indirect_call: local
            .indirect_call
            .clone()
            .map(|w| format!("{w} in the loop")),
        opaque: local.opaque.clone().map(|w| format!("{w} in the loop")),
        undefined: None,
    };
    let mut seen = BTreeSet::new();
    let mut queue = local.callees.iter().cloned().collect::<VecDeque<_>>();
    let mut checked_unlinks = BTreeSet::new();
    for callee in &local.current_node_calls {
        if safe_traversal && is_checked_unlink_primitive(callee, summaries) {
            checked_unlinks.insert(callee.clone());
        } else {
            queue.push_back(callee.clone());
        }
    }
    let repeated_checked_unlink = local
        .sequential_current_node_pairs
        .iter()
        .any(|(a, b)| checked_unlinks.contains(a) && checked_unlinks.contains(b));
    if repeated_checked_unlink {
        for callee in std::mem::take(&mut checked_unlinks) {
            queue.push_back(callee);
        }
    }
    while let Some(callee) = queue.pop_front() {
        if !seen.insert(callee.clone()) {
            continue;
        }
        if let Some(summary) = summaries.get(&callee) {
            frame.functions.push(callee.clone());
            if frame.link_write.is_none() {
                frame.link_write = summary
                    .link_write
                    .as_ref()
                    .map(|w| format!("{w} in `{callee}`"));
            }
            if frame.head_write.is_none() {
                frame.head_write =
                    head_chain_write(summary, &format!("in `{callee}`"), intermediates);
            }
            if frame.indirect_call.is_none() {
                frame.indirect_call = summary
                    .indirect_call
                    .as_ref()
                    .map(|w| format!("{w} in `{callee}`"));
            }
            if frame.opaque.is_none() {
                frame.opaque = summary
                    .opaque
                    .as_ref()
                    .map(|w| format!("{w} in `{callee}`"));
            }
            queue.extend(summary.callees.iter().cloned());
        } else if library.admits(&callee) {
            frame.library.push(callee);
        } else {
            match external_summaries.get(&callee) {
                Some(ExternalFrameEntry::Unique(summary)) => {
                    frame.functions.push(callee.clone());
                    if frame.link_write.is_none() {
                        frame.link_write = summary
                            .link_write
                            .as_ref()
                            .map(|w| format!("{w} in `{callee}`"));
                    }
                    if frame.head_write.is_none() {
                        frame.head_write =
                            head_chain_write(summary, &format!("in `{callee}`"), intermediates);
                    }
                    if frame.indirect_call.is_none() {
                        frame.indirect_call = summary
                            .indirect_call
                            .as_ref()
                            .map(|w| format!("{w} in `{callee}`"));
                    }
                    if frame.opaque.is_none() {
                        frame.opaque = summary
                            .opaque
                            .as_ref()
                            .map(|w| format!("{w} in `{callee}`"));
                    }
                    queue.extend(summary.callees.iter().cloned());
                }
                Some(ExternalFrameEntry::Interposable(reason))
                | Some(ExternalFrameEntry::Ambiguous(reason)) => {
                    if frame.undefined.is_none() {
                        frame.undefined = Some(reason.clone());
                    }
                }
                None => {
                    if frame.undefined.is_none() {
                        frame.undefined = Some(match library.refusal() {
                            None => {
                                format!(
                                    "`{callee}` is called in the frame and the unit does not define it"
                                )
                            }
                            Some(error) => format!(
                                "`{callee}` is called in the frame and the unit does not define it \
                                 (the declared frame effects were refused: {error})"
                            ),
                        });
                    }
                }
            }
        }
    }
    for callee in checked_unlinks {
        frame.functions.push(callee.clone());
        if let Some(UnlinkRole::DelegatesToPair(helper)) = summaries
            .get(&callee)
            .and_then(|summary| summary.unlink_role.as_ref())
        {
            frame.functions.push(helper.clone());
        }
    }
    frame.functions.sort();
    frame.functions.dedup();
    frame.library.sort();
    frame
}

/// Decide a pending loop once the unit's summaries are complete.
pub fn resolve(
    pending: PendingList,
    summaries: &BTreeMap<String, FrameSummary>,
    premises: &ListFinitenessPremises,
    rejected: Option<&str>,
    library: &ReadOnlyLibrary,
) -> ListBoundFact {
    resolve_with_external_frames(
        pending,
        summaries,
        premises,
        rejected,
        library,
        &ExternalFrameSummaries::default(),
    )
}

/// Decide a pending loop once the unit's summaries are complete, also
/// resolving non-local callees bottom-up against `external_summaries`
/// (card **W45-FB-LIST-EXTERNAL-CALLEE-FRAMES**).
pub fn resolve_with_external_frames(
    pending: PendingList,
    summaries: &BTreeMap<String, FrameSummary>,
    premises: &ListFinitenessPremises,
    rejected: Option<&str>,
    library: &ReadOnlyLibrary,
    external_summaries: &ExternalFrameSummaries,
) -> ListBoundFact {
    let PendingList {
        mut shape,
        header,
        local,
        detail,
    } = pending;
    let Some(header) = header else {
        return ListBoundFact::refused(
            ListRefusal::NotAListTraversal,
            detail.unwrap_or_else(|| "not a list traversal of rule 5l's header family".into()),
        );
    };
    if let Some(refusal) = decide(&shape)
        && refusal < ListRefusal::PremiseNotDeclared
    {
        return ListBoundFact::refused(refusal, detail.unwrap_or_default());
    }
    let head = header
        .head
        .clone()
        .expect("a head-member shape carries its head");
    shape.premise_declared = rejected.is_none() && premises.declares(&head.tag, &head.member);
    let frame = compose_with_external_frames(
        &local,
        summaries,
        library,
        header.safe,
        &head.intermediates,
        external_summaries,
    );
    shape.opaque_control |= frame.opaque.is_some();
    shape.frame_writes_links = frame.link_write.is_some();
    shape.frame_writes_head = frame.head_write.is_some();
    shape.frame_indirect_call = frame.indirect_call.is_some();
    shape.frame_callee_undefined = frame.undefined.is_some();
    let Some(refusal) = decide(&shape) else {
        let length = format!("|{}|", header.head_text.trim_start_matches('&'));
        return ListBoundFact {
            model_version: MODEL_VERSION,
            bound: Some(ListBound {
                list: format!("{}.{}", head.tag, head.member),
                head: header.head_text.clone(),
                cursor: header.cursor.clone(),
                traversal: if header.safe { "safe" } else { "plain" },
                direction: header.direction,
                bound: format!("{length} at loop entry"),
                measure: format!("{length} - k after k iterations"),
                premise: ListFinitenessPremises::spelling(&head.tag, &head.member),
                frame_functions: frame.functions,
                frame_library: frame.library,
            }),
            refusal: None,
            detail: None,
        };
    };
    let detail = match refusal {
        ListRefusal::PremiseNotDeclared => match rejected {
            Some(error) => format!("the premise file was rejected, so it declares nothing: {error}"),
            None => format!(
                "no premise declares `{}.{}`",
                head.tag, head.member
            ),
        },
        ListRefusal::OpaqueControl => frame.opaque.unwrap_or_else(|| {
            "the function calls a returns-twice function or holds inline assembly or a block literal"
                .into()
        }),
        ListRefusal::LabelInLoop => {
            "the loop holds a label or a `case` of a `switch` outside it".into()
        }
        ListRefusal::FrameWritesLinks => frame.link_write.unwrap_or_default(),
        ListRefusal::FrameWritesHead => frame.head_write.unwrap_or_default(),
        ListRefusal::FrameIndirectCall => frame.indirect_call.unwrap_or_default(),
        ListRefusal::FrameCalleeUndefined => frame.undefined.unwrap_or_default(),
        _ => detail.unwrap_or_default(),
    };
    ListBoundFact::refused(refusal, detail)
}

#[cfg(test)]
#[path = "../tests/unit/list_length_bound.rs"]
mod tests;
