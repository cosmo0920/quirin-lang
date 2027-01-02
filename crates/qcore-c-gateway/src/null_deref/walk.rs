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

//! The null consumer's walk of one function body (gateway rules 14k–14m,
//! 14o–14p): a forward, path-joining reading of the typed AST in which every
//! dereference is a check ([`qcore_core::null_deref::check`]).

use std::collections::{BTreeMap, BTreeSet};

use qcore_core::null_deref::{self as core, First, Nullness, Outcome, Proof, Source};
use qcore_schemas::contract::{ResourceContracts, ResourceReturnMode};
use serde_json::Value;

use qcore_core::null_conditional::{self, Facts, Mark};

use super::ast::{self, callee_name, is_pointer, kids, render, ty};
use super::conditional::{Cond, Root};
use super::count_guard::{self, Counts};
use super::scope::{self, ScopeDecl, StableDecl, StableStore};
use super::short_circuit::{self, IntConsts};
use crate::typed_c_ast::kind;
use qcore_core::null_member_scope::{self, CopyEvent, CopyLink};

/// A loop's fixed point is sought this many times before the function is
/// refused (fail-closed).
const LOOP_ITERATIONS: usize = 16;

/// Where a value lives, when the walk can name it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Place {
    /// A tracked local or formal, by declaration id.
    Var(String),
    /// A memory path rooted at a variable: `ROOT(^.FIELD|^|.FIELD)*`.
    Path(String),
}

/// A value as the walk reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Val {
    pub(super) null: Nullness,
    /// The formal whose entry value this is (or an offset of), for the
    /// inference of the clause (rule 14p).
    pub(super) origin: Option<usize>,
    /// Card NULL-MEMBER-SCOPE-ENTRY-INFERENCE: `(formal_index, tag, field)`
    /// of a stable member `P->FIELD` whose entry value this is (directly,
    /// through a copy, or an offset), for in-unit entry inference.
    pub(super) member_origin: Option<(usize, String, String)>,
    /// Where the value was read from, when it is exactly that place's value.
    pub(super) place: Option<Place>,
    /// A null pointer constant (for `p == NULL`).
    pub(super) null_constant: bool,
    /// A path fact that survived a non-character scalar store (C11 6.5p7).
    pub(super) effective_type: bool,
    /// The value's identity: every tracked variable holding the same value
    /// (a copy `q = p`, or an offset of it) carries the same one, so a test
    /// or a dereference of one decides them all. A new one at each other
    /// assignment.
    pub(super) ident: Option<usize>,
    /// Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): the value's
    /// well-formed mark, what it rests on, and (a singular sub-message) the
    /// place a NULL test of it makes present.
    pub(super) mark: Option<Mark>,
    pub(super) roots: BTreeSet<Root>,
    pub(super) present: Option<String>,
}

impl Val {
    fn of(null: Nullness) -> Self {
        Self {
            null,
            origin: None,
            member_origin: None,
            place: None,
            null_constant: false,
            effective_type: false,
            ident: None,
            mark: None,
            roots: BTreeSet::new(),
            present: None,
        }
    }

    fn scalar() -> Self {
        Self::of(Nullness::maybe(Source::Other("scalar".into())))
    }

    fn address() -> Self {
        Self::of(Nullness::proved(Proof::Address))
    }

    /// `self ± n`: the same nullness and origin, no longer the place's value.
    fn offset(&self) -> Self {
        Self {
            null: core::offset(&self.null),
            origin: self.origin,
            member_origin: self.member_origin.clone(),
            place: None,
            null_constant: false,
            effective_type: self.effective_type,
            ident: self.ident,
            mark: None,
            roots: BTreeSet::new(),
            present: None,
        }
    }

    fn join(&self, other: &Self) -> Self {
        let mark = null_conditional::join_marks(self.mark.as_ref(), other.mark.as_ref());
        Self {
            roots: if mark.is_some() {
                self.roots.union(&other.roots).cloned().collect()
            } else {
                BTreeSet::new()
            },
            present: if mark.is_some() && self.present == other.present {
                self.present.clone()
            } else {
                None
            },
            mark,
            null: self.null.join(&other.null),
            origin: if self.origin == other.origin {
                self.origin
            } else {
                None
            },
            member_origin: if self.member_origin == other.member_origin {
                self.member_origin.clone()
            } else {
                None
            },
            place: if self.place == other.place {
                self.place.clone()
            } else {
                None
            },
            null_constant: self.null_constant && other.null_constant,
            effective_type: self.effective_type || other.effective_type,
            ident: if self.ident == other.ident {
                self.ident
            } else {
                None
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PathFact {
    null: Nullness,
    effective_type: bool,
}

/// The facts on one set of reaching paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct State {
    pub(super) live: bool,
    /// Every reaching path is the straight-line prefix from entry.
    definite: bool,
    pub(super) vars: BTreeMap<String, Val>,
    paths: BTreeMap<String, PathFact>,
    /// Per formal, what the reaching paths did first with its entry value.
    firsts: Vec<BTreeSet<First>>,
    /// Card NULL-MEMBER-SCOPE-ENTRY-INFERENCE: per `(formal, tag, field)` of
    /// a tracked formal pointing to a record with a stable member in force,
    /// what the reaching paths did first with `P->FIELD`.
    member_firsts: BTreeMap<(usize, String, String), BTreeSet<First>>,
    /// Card NULL-COUNT-GUARD (rule 105): count facts.
    counts: Counts,
    /// Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): the conditional
    /// facts on every reaching path (empty unless the walk can hold a mark).
    pub(super) facts: Facts,
    /// Card FQ-79 (NULL-MEMBER-COPY-TEST-PATH): per tracked local assigned
    /// from a memory path, the path's key and the link (`Exact` or `Kept`),
    /// so a non-null test of the copy decides the path.
    copies: BTreeMap<String, (String, CopyLink)>,
    /// Card OTEL-NULL-SHORT-CIRCUIT-FORMAL: known integer-constant values of
    /// eligible local variables on every reaching path.
    pub(super) int_consts: IntConsts,
}

impl State {
    fn dead(formals: usize) -> Self {
        Self {
            live: false,
            definite: false,
            vars: BTreeMap::new(),
            paths: BTreeMap::new(),
            firsts: vec![BTreeSet::new(); formals],
            member_firsts: BTreeMap::new(),
            counts: Counts::default(),
            facts: Facts::new(),
            copies: BTreeMap::new(),
            int_consts: IntConsts::default(),
        }
    }

    fn join(&self, other: &Self) -> Self {
        if !self.live {
            return other.clone();
        }
        if !other.live {
            return self.clone();
        }
        let vars = self
            .vars
            .iter()
            .filter_map(|(id, value)| other.vars.get(id).map(|o| (id.clone(), value.join(o))))
            .collect();
        let paths = self
            .paths
            .iter()
            .filter_map(|(key, fact)| {
                other.paths.get(key).map(|o| {
                    (
                        key.clone(),
                        PathFact {
                            null: fact.null.join(&o.null),
                            effective_type: fact.effective_type || o.effective_type,
                        },
                    )
                })
            })
            .collect();
        let firsts = self
            .firsts
            .iter()
            .zip(&other.firsts)
            .map(|(a, b)| a.union(b).copied().collect())
            .collect();
        let mut member_firsts = self.member_firsts.clone();
        for (key, set) in &other.member_firsts {
            member_firsts
                .entry(key.clone())
                .or_default()
                .extend(set.iter().copied());
        }
        let counts = self.counts.join(&self.vars, &other.counts, &other.vars);
        // Card FQ-79: a copy stays linked only when both sides link it to the
        // same path.
        let copies = self
            .copies
            .iter()
            .filter_map(|(id, (key, link))| {
                let (other_key, other_link) = other.copies.get(id)?;
                if other_key != key {
                    return None;
                }
                let joined = null_member_scope::join_copy_links(link, other_link)?;
                Some((id.clone(), (key.clone(), joined)))
            })
            .collect();
        Self {
            live: true,
            definite: false,
            vars,
            paths,
            firsts,
            member_firsts,
            counts,
            facts: self.facts.join(&other.facts),
            copies,
            int_consts: self.int_consts.join(&other.int_consts),
        }
    }

    fn not_definite(mut self) -> Self {
        self.definite = false;
        self
    }
}

/// One recorded check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CheckRecord {
    pub(super) id: usize,
    /// Card NULL-CANDIDATE-TRIAGE: the checked node's AST key (the witness
    /// search finds the dereference by it).
    pub(super) key: String,
    pub(super) kind: &'static str,
    pub(super) line: usize,
    pub(super) subject: String,
    pub(super) outcome: Outcome,
}

/// A declared `quant null-deref` clause set of one function, as callers and
/// the body see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Declared {
    pub(super) parameters: usize,
    /// Position -> the clause text.
    pub(super) positions: BTreeMap<usize, String>,
    /// The hold, when the declaration is not in force.
    pub(super) held: Option<String>,
}

/// An in-unit summary (rule 14p): the inferred clause positions and whether
/// every return is non-null.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Summary {
    pub(super) derefs: BTreeSet<usize>,
    /// Card NULL-MEMBER-SCOPE-ENTRY-INFERENCE: in-unit inferred stable-member
    /// scope entries (`P->FIELD`), carried to in-unit callers.
    pub(super) member_scopes: Vec<scope::ScopeEntry>,
    pub(super) returns_non_null: bool,
    /// Card NULL-CANDIDATE-TRIAGE: the declarations the summary rests on
    /// (a caller that reads it rests on them too).
    pub(super) dependencies: BTreeSet<String>,
}

/// Card NULL-CANDIDATE-TRIAGE (rule 14t): a declared non-null member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MemberDecl {
    /// The declaration that carries it.
    pub(super) host: String,
    /// The hold, when the declaration is not in force.
    pub(super) held: Option<String>,
}

/// Card NULL-CANDIDATE-TRIAGE (rule 14u): a declared non-null result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ResultDecl {
    pub(super) held: Option<String>,
}

/// Card NULL-CANDIDATE-TRIAGE: one store to a declared member.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct MemberStore {
    /// `TAG.FIELD`.
    pub member: String,
    pub function: String,
    pub line: usize,
    /// Card FQ-64 (NULL-MEMBER-WHOLE-OBJECT-WRITES): `assignment` (an
    /// assignment or compound update), `initializer` (an initializer list)
    /// or `whole-object` (a struct assignment of a `struct TAG` lvalue or a
    /// typed fill or copy of one: examined, never proved). Written only for
    /// `whole-object`, so the other records keep their bytes.
    #[serde(skip_serializing_if = "kind_is_implicit")]
    pub kind: &'static str,
    /// The stored value's check class (`proved`, `moved`, `candidate`,
    /// `violation`, ...): the store keeps the declaration only when it is
    /// discharged.
    pub outcome: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// Card NULL-MEMBER-INVARIANT-SCOPE: the stable members the stored
    /// value's proof rests on (absent when none).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub relies: Vec<String>,
}

fn kind_is_implicit(kind: &&'static str) -> bool {
    *kind != WHOLE_OBJECT
}

/// Card FQ-64: the store kind of a whole-object write (rules 14t and 14x).
pub(super) const WHOLE_OBJECT: &str = "whole-object";

/// Card FQ-64 (NULL-MEMBER-WHOLE-OBJECT-WRITES): a whole-object write the
/// walk cannot attribute to a declared or stable member: a fill or copy
/// (`memset`, `memcpy`, ...) whose destination, casts stripped, is a pointer
/// to no record (`void *`, `char *`, ...) and not a member or element
/// sub-object, in a unit that completes a record carrying a declared or
/// stable member. Sized only: it decides nothing, and the declarations it
/// may reach stay premised (`construction`, `whole-object`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct UntypedWrite {
    pub function: String,
    pub line: usize,
    pub callee: String,
    /// The destination's type, casts stripped, as Clang spells it.
    pub destination: String,
}

/// Card NULL-CANDIDATE-TRIAGE (rule 14v): a pointer actual of a call to a
/// function this unit neither defines nor declares, judged as a check would
/// be, for cross-unit travel.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ExternalCall {
    pub function: String,
    pub callee: String,
    pub position: usize,
    pub arguments: usize,
    pub line: usize,
    pub subject: String,
    pub outcome: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub proofs: Vec<String>,
}

/// The C struct tag a member access reads (`struct TAG *` for `->`,
/// `struct TAG` for `.`), from the base's type spelling, through the unit's
/// typedefs (`T_t *` with `typedef struct T_s T_t`).
pub(super) fn record_tag(unit: &ast::Unit, base: &str, arrow: bool) -> Option<String> {
    let words = |text: &str| {
        text.replace('*', " * ")
            .split_whitespace()
            .filter(|w| !matches!(*w, "const" | "volatile" | "restrict" | "__restrict"))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let mut record = words(base);
    if arrow {
        if record.last().map(String::as_str) != Some("*") {
            return None;
        }
        record.pop();
        if record.contains(&"*".to_owned()) {
            return None;
        }
    }
    for _ in 0..8 {
        match record.as_slice() {
            [s, tag] if s == "struct" => return Some(tag.clone()),
            [name] => record = words(unit.typedefs.get(name)?),
            _ => return None,
        }
    }
    None
}

/// Card NULL-MEMBER-ENCLOSING-OBJECT-WRITES: classification of a type
/// spelling as a by-value record (arrays stripped, typedefs resolved).
#[derive(Clone, Debug, PartialEq, Eq)]
enum FieldRecord {
    /// Definitely not a record held by value (pointer, function pointer,
    /// scalar, enumeration).
    NotRecord,
    /// A record held by value, by its canonical key (`struct TAG`,
    /// `union TAG`, or a typedef'd anonymous record's name).
    Record(String),
    /// Could not resolve the spelling (malformed brackets, typedef cycle or
    /// depth > 8, unrecognized non-primitive type).
    Unreadable,
}

/// Card NULL-MEMBER-ENCLOSING-OBJECT-WRITES: the `struct TAG` records
/// transitively held by value inside a record, plus whether any record or
/// field along the closure was unreadable (incomplete or unparsed).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct EnclosedRecords {
    tags: BTreeSet<String>,
    unreadable: bool,
}

fn strip_array_suffixes(mut text: &str) -> Option<&str> {
    text = text.trim();
    while let Some(prefix) = text.strip_suffix(']') {
        let open = prefix.rfind('[')?;
        text = prefix[..open].trim_end();
    }
    if text.contains('[') || text.contains(']') {
        return None;
    }
    Some(text)
}

fn is_primitive_scalar_word(word: &str) -> bool {
    matches!(
        word,
        "void"
            | "char"
            | "signed"
            | "unsigned"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "_Bool"
            | "__int128"
            | "_Complex"
            | "_Imaginary"
            | "__float128"
            | "_Float16"
            | "__bf16"
    )
}

fn field_record(unit: &ast::Unit, spelled: &str) -> FieldRecord {
    let mut current = spelled.trim().to_owned();
    for _ in 0..8 {
        if current.is_empty() {
            return FieldRecord::Unreadable;
        }
        if current.contains("(unnamed ") || current.contains("(anonymous ") {
            return if current.contains('*') {
                FieldRecord::NotRecord
            } else {
                FieldRecord::Unreadable
            };
        }
        // Any pointer, pointer-to-array, or function pointer is never a
        // record held by value.
        if current.contains('*') || current.contains('(') {
            return FieldRecord::NotRecord;
        }
        let Some(base) = strip_array_suffixes(&current) else {
            return FieldRecord::Unreadable;
        };
        let words = base
            .split_whitespace()
            .filter(|w| {
                !matches!(
                    *w,
                    "const"
                        | "volatile"
                        | "restrict"
                        | "__restrict"
                        | "_Nonnull"
                        | "_Nullable"
                        | "_Atomic"
                )
            })
            .collect::<Vec<_>>();
        match words.as_slice() {
            [] => return FieldRecord::Unreadable,
            ["struct", tag] => {
                let key = format!("struct {tag}");
                if unit.record_field_types.contains_key(&key) {
                    return FieldRecord::Record(key);
                }
                if unit.record_field_types.contains_key(*tag) {
                    return FieldRecord::Record((*tag).to_owned());
                }
                return FieldRecord::Record(key);
            }
            ["union", tag] => {
                let key = format!("union {tag}");
                if unit.record_field_types.contains_key(&key) {
                    return FieldRecord::Record(key);
                }
                if unit.record_field_types.contains_key(*tag) {
                    return FieldRecord::Record((*tag).to_owned());
                }
                return FieldRecord::Record(key);
            }
            ["enum", ..] => return FieldRecord::NotRecord,
            words if words.iter().all(|w| is_primitive_scalar_word(w)) => {
                return FieldRecord::NotRecord;
            }
            [name] => {
                if unit.record_field_types.contains_key(*name) {
                    return FieldRecord::Record((*name).to_owned());
                }
                if unit.enum_typedefs.contains(*name) {
                    return FieldRecord::NotRecord;
                }
                let Some(next) = unit.typedefs.get(*name) else {
                    return FieldRecord::Unreadable;
                };
                if next.trim() == *name {
                    return FieldRecord::Unreadable;
                }
                current = next.trim().to_owned();
            }
            _ => return FieldRecord::Unreadable,
        }
    }
    FieldRecord::Unreadable
}

fn enclosed_records(unit: &ast::Unit, root: String) -> EnclosedRecords {
    let mut out = EnclosedRecords::default();
    let mut visited = BTreeSet::new();
    let mut worklist = vec![root];
    while let Some(key) = worklist.pop() {
        if !visited.insert(key.clone()) {
            continue;
        }
        if let Some(tag) = key.strip_prefix("struct ") {
            out.tags.insert(tag.to_owned());
        }
        let Some(fields) = unit.record_field_types.get(&key) else {
            out.unreadable = true;
            continue;
        };
        for field_ty in fields {
            match field_record(unit, field_ty) {
                FieldRecord::NotRecord => {}
                FieldRecord::Record(child) => worklist.push(child),
                FieldRecord::Unreadable => out.unreadable = true,
            }
        }
    }
    out
}

/// What the walk reads besides the body.
pub(super) struct Env<'a> {
    pub(super) unit: &'a ast::Unit,
    pub(super) resource: &'a ResourceContracts,
    /// Card RSCM-NO-RETURN-OUTSIDE-CUSTODY: callees declared with
    /// `resource_no_return()` in `self.resource`.
    pub(super) declared_no_return: &'a BTreeSet<String>,
    /// Checked custody results require this property's independent source proof.
    pub(super) checked_results: &'a BTreeSet<String>,
    pub(super) declared: &'a BTreeMap<String, Declared>,
    pub(super) summaries: &'a BTreeMap<String, Summary>,
    /// Card NULL-TRAVEL-CALLER-REINFERENCE: confirmed cross-unit callee
    /// exported preconditions for a caller unit's second null pass.
    pub(super) travelled: &'a BTreeMap<String, super::TravelledCallee>,
    pub(super) newlines: &'a [usize],
    /// Card NULL-CANDIDATE-TRIAGE: declared non-null members, by (tag, field).
    pub(super) members: &'a BTreeMap<(String, String), MemberDecl>,
    /// Card NULL-CANDIDATE-TRIAGE: declared non-null results, by function.
    pub(super) results: &'a BTreeMap<String, ResultDecl>,
    /// Card NULL-MEMBER-INVARIANT-SCOPE: stable members, by (tag, field).
    pub(super) stable: &'a BTreeMap<(String, String), StableDecl>,
    /// Card NULL-MEMBER-INVARIANT-SCOPE: function-scope entries, by function.
    pub(super) scopes: &'a BTreeMap<String, ScopeDecl>,
    /// Card NULL-TRIAGE-UNRESOLVED-PATHS (rule 15q): declared integer result
    /// ranges, by function (the path search reads them as bounds).
    pub(super) ranges: &'a BTreeMap<String, super::range::RangeDecl>,
    /// Card NULL-TRIAGE-UNRESOLVED-PATHS (rule 15q): this unit's validated
    /// summaries of integer result ranges, by function.
    pub(super) range_summaries: &'a BTreeMap<String, (i128, i128)>,
    /// Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): the well-formed
    /// results in force and the `quant wellformed` clauses.
    pub(super) wellformed: super::wellformed::View<'a>,
}

impl Env<'_> {
    /// Whether `callee_name` never returns: declared `noreturn` in the unit's
    /// C AST, declared with `resource_no_return()` in `self.resource`, or in
    /// the non-contracted exit boundary.
    pub(super) fn is_no_return(&self, callee_name: &str) -> bool {
        self.unit.no_return.contains(callee_name)
            || self.declared_no_return.contains(callee_name)
            || ast::non_contracted_no_return(callee_name)
    }
}

/// The entry fact of a formal under a clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    Declared(String),
    Held(String),
    Inferred(String),
}

struct LoopFrame {
    breaks: State,
    continues: State,
    /// A switch's frame: a `break` ends it, a `continue` passes through.
    switch: bool,
}

/// What one walk found.
pub(super) struct Walked {
    pub(super) checks: Vec<CheckRecord>,
    pub(super) reasons: Vec<String>,
    pub(super) assumptions: BTreeSet<String>,
    /// Per formal, what every terminating path did first.
    pub(super) exits: Vec<BTreeSet<First>>,
    /// Card NULL-MEMBER-SCOPE-ENTRY-INFERENCE: per `(formal, tag, field)` of
    /// a stable member in force, what every terminating path did first with
    /// `P->FIELD`.
    pub(super) member_exits: BTreeMap<(usize, String, String), BTreeSet<First>>,
    pub(super) returns: Option<Nullness>,
    /// Declared and inferred callees whose clause an actual met.
    pub(super) consulted: BTreeSet<String>,
    /// Calls through a function pointer (not inventoried as checks).
    pub(super) indirect_calls: usize,
    /// Card NULL-CANDIDATE-TRIAGE: stores to declared members.
    pub(super) member_stores: Vec<MemberStore>,
    /// Card NULL-CANDIDATE-TRIAGE: pointer actuals of external calls.
    pub(super) external_calls: Vec<ExternalCall>,
    /// Card NULL-MEMBER-INVARIANT-SCOPE: stores to stable members.
    pub(super) stable_stores: Vec<StableStore>,
    /// Card FQ-64: whole-object writes through an untyped pointer.
    pub(super) untyped_writes: Vec<UntypedWrite>,
    /// The function's returns, joined (for a declared result's check).
    pub(super) returns_null_on_a_path: bool,
    /// Card OTEL-PROTO-NULL-CONDITIONAL-READING: the formal positions whose
    /// mark a proof or a discharge used, and the inferred callee clauses a
    /// call did not discharge.
    pub(super) wellformed_consulted: BTreeSet<usize>,
    pub(super) wellformed_undischarged: BTreeSet<(String, usize)>,
}

pub(super) struct Walker<'a> {
    pub(super) env: &'a Env<'a>,
    pub(super) function: String,
    formals: Vec<(String, String, bool)>,
    /// Card NULL-MEMBER-SCOPE-ENTRY-INFERENCE: tracked formal decl id -> index.
    formal_index: BTreeMap<String, usize>,
    pub(super) tracked: BTreeSet<String>,
    locals: BTreeSet<String>,
    pub(super) recording: bool,
    sites: BTreeMap<String, usize>,
    checks: BTreeMap<usize, CheckRecord>,
    reasons: Vec<String>,
    pub(super) assumptions: BTreeSet<String>,
    /// Card OTEL-PROTO-NULL-CONDITIONAL-READING: the conditional reading.
    pub(super) cond: Cond,
    loops: Vec<LoopFrame>,
    /// Each enclosing switch's entry state and the loop depth it was entered at.
    switches: Vec<(State, usize)>,
    gotos: BTreeMap<String, State>,
    backward: BTreeSet<String>,
    exits: Vec<BTreeSet<First>>,
    /// Card NULL-MEMBER-SCOPE-ENTRY-INFERENCE: per `(formal, tag, field)`,
    /// collected across all terminating paths.
    member_exits: BTreeMap<(usize, String, String), BTreeSet<First>>,
    returns: Option<Nullness>,
    pub(super) consulted: BTreeSet<String>,
    indirect_calls: BTreeSet<usize>,
    member_stores: BTreeMap<(usize, String), MemberStore>,
    external_calls: BTreeMap<(usize, usize), ExternalCall>,
    /// Card NULL-MEMBER-INVARIANT-SCOPE: each tracked pointer variable's
    /// pointee struct tag, and the stores to stable members.
    pointee: BTreeMap<String, String>,
    stable_stores: BTreeMap<(usize, String), StableStore>,
    /// Card FQ-64: whole-object writes through an untyped pointer.
    untyped_writes: BTreeMap<usize, UntypedWrite>,
    /// Card NULL-COUNT-GUARD (rule 105): the unsigned
    /// integer locals and formals whose address is never taken.
    counts: BTreeSet<String>,
    /// Card OTEL-NULL-SHORT-CIRCUIT-FORMAL: eligible integer locals (by id ->
    /// desugared type spelling) whose constant values are tracked.
    int_locals: BTreeMap<String, String>,
    /// True only while evaluating a peeled loop's first-iteration condition.
    short_circuit_peel: bool,
}

/// The AST key of a node (its id, else its offset).
pub(super) fn node_key(node: &Value) -> String {
    node["id"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("@{}", node["o"]))
}

pub(super) fn strip(node: &Value) -> &Value {
    let mut node = node;
    while matches!(
        kind(node),
        "ParenExpr" | "ConstantExpr" | "ExprWithCleanups"
    ) || (kind(node) == "UnaryOperator" && node["opcode"] == "__extension__")
    {
        match kids(node).next() {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

fn present(node: &Value) -> bool {
    node.as_object().is_some_and(|o| o.contains_key("kind"))
}

impl<'a> Walker<'a> {
    /// Analyse `function`'s body with `entries` and `inferred_scopes` in force
    /// at its formals.
    pub(super) fn walk(
        env: &'a Env<'a>,
        name: &str,
        function: &Value,
        entries: &BTreeMap<usize, Entry>,
        inferred_scopes: &[scope::ScopeEntry],
        marks: &super::wellformed::Clauses,
    ) -> Walked {
        let formals = kids(function)
            .filter(|c| kind(c) == "ParmVarDecl")
            .map(|c| {
                (
                    c["id"].as_str().unwrap_or("").to_owned(),
                    c["name"].as_str().unwrap_or("").to_owned(),
                    is_pointer(ty(c)),
                )
            })
            .collect::<Vec<_>>();
        let body = kids(function).find(|c| kind(c) == "CompoundStmt");
        let mut taken = BTreeSet::new();
        let mut locals = BTreeSet::new();
        let mut tracked = BTreeSet::new();
        if let Some(body) = body {
            ast::address_taken(body, &mut taken);
        }
        fn declared_locals(node: &Value, out: &mut Vec<Value>) {
            if kind(node) == "VarDecl" {
                out.push(node.clone());
            }
            for child in kids(node) {
                declared_locals(child, out);
            }
        }
        let mut declared = Vec::new();
        if let Some(body) = body {
            declared_locals(body, &mut declared);
        }
        // Card NULL-COUNT-GUARD (rule 105): the counts.
        let counts = kids(function)
            .filter(|c| kind(c) == "ParmVarDecl")
            .chain(
                declared
                    .iter()
                    .filter(|d| !matches!(d["storageClass"].as_str(), Some("static" | "extern"))),
            )
            .filter(|d| count_guard::is_unsigned(ty(d)))
            .filter_map(|d| d["id"].as_str())
            .filter(|id| !taken.contains(*id))
            .map(str::to_owned)
            .collect::<BTreeSet<_>>();
        for (id, _, pointer) in &formals {
            locals.insert(id.clone());
            if *pointer && !taken.contains(id) {
                tracked.insert(id.clone());
            }
        }
        for decl in &declared {
            let Some(id) = decl["id"].as_str() else {
                continue;
            };
            let storage = decl["storageClass"].as_str();
            if matches!(storage, Some("static" | "extern")) {
                continue;
            }
            locals.insert(id.to_owned());
            let spelled = ty(decl);
            if is_pointer(spelled) && !spelled.contains("volatile") && !taken.contains(id) {
                tracked.insert(id.to_owned());
            }
        }
        // Card NULL-MEMBER-INVARIANT-SCOPE: the struct a tracked pointer
        // variable points to, when it is one with a stable member.
        let mut pointee = BTreeMap::new();
        if !env.stable.is_empty() {
            let typed = kids(function)
                .filter(|c| kind(c) == "ParmVarDecl")
                .chain(declared.iter());
            for decl in typed {
                let Some(id) = decl["id"].as_str() else {
                    continue;
                };
                if tracked.contains(id)
                    && let Some(tag) = record_tag(env.unit, ty(decl), true)
                    && env.stable.keys().any(|(t, _)| *t == tag)
                {
                    pointee.insert(id.to_owned(), tag);
                }
            }
        }
        let mut backward = BTreeSet::new();
        if let Some(body) = body {
            let mut order = 0;
            let mut labels = BTreeMap::new();
            let mut gotos = Vec::new();
            ast::labels_and_gotos(body, &mut order, &mut labels, &mut gotos);
            for (label, at) in gotos {
                if labels.get(&label).is_some_and(|defined| *defined < at) {
                    backward.insert(label);
                }
            }
        }
        let count = formals.len();
        // Card OTEL-PROTO-NULL-CONDITIONAL-READING: facts and marks only in
        // a walk that can hold a mark.
        let mut cond = Cond::default();
        if env.unit.protocol.any()
            && (!marks.is_empty()
                || body.is_some_and(|b| {
                    let mut callees = BTreeSet::new();
                    ast::callees(b, &mut callees);
                    callees.iter().any(|c| env.wellformed.results.contains(c))
                }))
        {
            cond.enabled = true;
            cond.scalars = Cond::scalars_of(function, &taken);
        }
        // Card OTEL-NULL-SHORT-CIRCUIT-FORMAL: eligible integer locals whose
        // constant values are tracked.
        let int_locals = short_circuit::eligible_locals(function, &taken);
        let formal_index = formals
            .iter()
            .enumerate()
            .filter(|&(_index, (id, _, pointer))| *pointer && tracked.contains(id))
            .map(|(index, (id, _, _pointer))| (id.clone(), index))
            .collect::<BTreeMap<_, _>>();
        let mut member_firsts = BTreeMap::new();
        if !env.stable.is_empty() {
            for (index, (id, _, pointer)) in formals.iter().enumerate() {
                if !*pointer || !tracked.contains(id) {
                    continue;
                }
                let Some(tag) = pointee.get(id) else {
                    continue;
                };
                for ((stable_tag, field), decl) in env.stable {
                    if stable_tag == tag && decl.held.is_none() {
                        member_firsts.insert(
                            (index, tag.clone(), field.clone()),
                            BTreeSet::from([First::Pending]),
                        );
                    }
                }
            }
        }
        let mut walker = Walker {
            env,
            function: name.to_owned(),
            formals,
            formal_index,
            tracked,
            locals,
            recording: true,
            sites: BTreeMap::new(),
            checks: BTreeMap::new(),
            reasons: Vec::new(),
            assumptions: BTreeSet::new(),
            cond,
            loops: Vec::new(),
            switches: Vec::new(),
            gotos: BTreeMap::new(),
            backward,
            exits: vec![BTreeSet::new(); count],
            member_exits: BTreeMap::new(),
            returns: None,
            consulted: BTreeSet::new(),
            indirect_calls: BTreeSet::new(),
            member_stores: BTreeMap::new(),
            external_calls: BTreeMap::new(),
            pointee,
            stable_stores: BTreeMap::new(),
            untyped_writes: BTreeMap::new(),
            counts,
            int_locals,
            short_circuit_peel: false,
        };
        let mut state = State {
            live: true,
            definite: true,
            vars: BTreeMap::new(),
            paths: BTreeMap::new(),
            firsts: vec![BTreeSet::from([First::Pending]); count],
            member_firsts,
            counts: Counts::default(),
            facts: Facts::new(),
            copies: BTreeMap::new(),
            int_consts: IntConsts::default(),
        };
        let parameter_sites = kids(function)
            .filter(|c| kind(c) == "ParmVarDecl")
            .map(|c| walker.site(c))
            .collect::<Vec<_>>();
        for (index, (id, pname, pointer)) in walker.formals.clone().iter().enumerate() {
            if !*pointer {
                continue;
            }
            let null = match entries.get(&index) {
                Some(Entry::Declared(text)) => {
                    walker
                        .assumptions
                        .insert(format!("declared: `{name}` {text}"));
                    Nullness::proved(Proof::Precondition(format!("declared: {text}")))
                }
                Some(Entry::Held(hold)) => {
                    Nullness::proved(Proof::Precondition(format!("held: {hold}")))
                }
                Some(Entry::Inferred(text)) => {
                    walker
                        .assumptions
                        .insert(format!("inferred: `{name}` {text}"));
                    Nullness::proved(Proof::Precondition(format!("inferred: {text}")))
                }
                None => Nullness::maybe(Source::Formal(pname.clone())),
            };
            if walker.tracked.contains(id) {
                state.vars.insert(
                    id.clone(),
                    Val {
                        null,
                        origin: Some(index),
                        member_origin: None,
                        place: Some(Place::Var(id.clone())),
                        null_constant: false,
                        effective_type: false,
                        ident: parameter_sites.get(index).copied(),
                        mark: None,
                        roots: BTreeSet::new(),
                        present: None,
                    },
                );
            } else {
                state.paths.insert(
                    format!("g:{id}"),
                    PathFact {
                        null,
                        effective_type: false,
                    },
                );
            }
        }
        // Card NULL-MEMBER-INVARIANT-SCOPE (rule 14z): a declared scope
        // entry's member is non-null at entry (held when the declaration is).
        if let Some(scope) = env.scopes.get(name)
            && scope.parameters == walker.formals.len()
        {
            for entry in &scope.entries {
                let Some((id, _, true)) = walker.formals.get(entry.position).cloned() else {
                    continue;
                };
                let proof = match &scope.held {
                    Some(hold) => Proof::Precondition(format!("held: {hold}")),
                    None => {
                        walker
                            .assumptions
                            .insert(format!("declared: `{name}` {}", entry.text));
                        Proof::Precondition(format!("declared: {}", entry.text))
                    }
                };
                state.paths.insert(
                    format!("{}^.{}", walker.var_root(&id), entry.field),
                    PathFact {
                        null: Nullness::proved(proof),
                        effective_type: false,
                    },
                );
            }
        }
        // Card NULL-MEMBER-SCOPE-ENTRY-INFERENCE: an inferred stable-member
        // scope entry is non-null at entry, resting on the stable declaration.
        for entry in inferred_scopes {
            let Some((id, _, true)) = walker.formals.get(entry.position).cloned() else {
                continue;
            };
            let member = format!("{}.{}", entry.tag, entry.field);
            let stable_dep = null_member_scope::stable_name(&member);
            walker
                .assumptions
                .insert(format!("inferred: `{name}` {}", entry.text));
            walker.consulted.insert(stable_dep.clone());
            let proofs = BTreeSet::from([
                Proof::Precondition(format!("inferred: {}", entry.text)),
                Proof::NonNullResult(stable_dep),
            ]);
            state.paths.insert(
                format!("{}^.{}", walker.var_root(&id), entry.field),
                PathFact {
                    null: Nullness::NonNull(proofs),
                    effective_type: false,
                },
            );
        }
        // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): a formal under
        // a `quant wellformed` clause is marked at entry.
        if walker.cond.enabled {
            for (index, (form, _)) in marks {
                let Some((id, _, true)) = walker.formals.get(*index).cloned() else {
                    continue;
                };
                let mark = match form {
                    null_conditional::Form::Message => Some(Mark::Message),
                    null_conditional::Form::Array { count } => walker
                        .formals
                        .get(*count)
                        .map(|(count_id, _, _)| count_id.clone())
                        .filter(|count_id| walker.cond.scalars.contains_key(count_id))
                        .map(|count_id| Mark::Array {
                            count: format!("s:{count_id}"),
                        }),
                };
                if let Some(value) = state.vars.get_mut(&id) {
                    value.roots = if mark.is_some() {
                        BTreeSet::from([Root::Formal(*index)])
                    } else {
                        BTreeSet::new()
                    };
                    value.mark = mark;
                }
            }
        }
        match body {
            Some(body) => {
                let end = walker.stmt(body, state);
                if end.live {
                    walker.exit(&end);
                }
            }
            None => walker.reason("null-import-failure: the definition has no body".into()),
        }
        let returns_null_on_a_path = match &walker.returns {
            Some(Nullness::Null) => true,
            Some(Nullness::Maybe(sources)) => sources.contains(&Source::NullLiteral),
            _ => false,
        };
        Walked {
            checks: walker.checks.into_values().collect(),
            reasons: walker.reasons,
            assumptions: walker.assumptions,
            exits: walker.exits,
            member_exits: walker.member_exits,
            returns: walker.returns,
            consulted: walker.consulted,
            indirect_calls: walker.indirect_calls.len(),
            member_stores: walker.member_stores.into_values().collect(),
            external_calls: walker.external_calls.into_values().collect(),
            stable_stores: walker.stable_stores.into_values().collect(),
            untyped_writes: walker.untyped_writes.into_values().collect(),
            returns_null_on_a_path,
            wellformed_consulted: walker.cond.consulted,
            wellformed_undischarged: walker.cond.undischarged,
        }
    }

    fn reason(&mut self, reason: String) {
        if !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
    }

    pub(super) fn line(&self, node: &Value) -> usize {
        node["o"]
            .as_u64()
            .map(|offset| {
                let offset = offset as usize;
                self.env.newlines.partition_point(|n| *n < offset) + 1
            })
            .unwrap_or(0)
    }

    pub(super) fn site(&mut self, node: &Value) -> usize {
        let key = node["id"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("@{}", node["o"]));
        let next = self.sites.len();
        *self.sites.entry(key).or_insert(next)
    }

    fn exit(&mut self, state: &State) {
        for (index, firsts) in state.firsts.iter().enumerate() {
            self.exits[index].extend(firsts.iter().copied());
        }
        for (key, firsts) in &state.member_firsts {
            self.member_exits
                .entry(key.clone())
                .or_default()
                .extend(firsts.iter().copied());
        }
    }

    // -----------------------------------------------------------------------
    // Places and facts
    // -----------------------------------------------------------------------

    fn set_place(state: &mut State, place: &Place, null: Nullness) {
        match place {
            Place::Var(id) => {
                if let Some(value) = state.vars.get_mut(id) {
                    value.null = null;
                }
            }
            Place::Path(key) => {
                state.paths.insert(
                    key.clone(),
                    PathFact {
                        null,
                        effective_type: false,
                    },
                );
            }
        }
    }

    /// Give `value`'s place, and every tracked variable holding the same
    /// value, the null-ness `null`.
    fn set_value(state: &mut State, value: &Val, null: Nullness) {
        let mut copies = BTreeSet::new();
        if let Some(ident) = value.ident {
            for (id, held) in &mut state.vars {
                if held.ident == Some(ident) {
                    held.null = null.clone();
                    copies.insert(id.clone());
                }
            }
        }
        if let Some(Place::Var(id)) = &value.place {
            copies.insert(id.clone());
        }
        // Card FQ-79 (NULL-MEMBER-COPY-TEST-PATH): a copy linked to a memory
        // path gives the path its non-null fact (never a NULL one), unless
        // the path already holds a non-null fact of its own.
        for id in copies {
            let Some((key, link)) = state.copies.get(&id) else {
                continue;
            };
            if matches!(
                state.paths.get(key),
                Some(PathFact {
                    null: Nullness::NonNull(_),
                    ..
                })
            ) {
                continue;
            }
            if let Some(fact) = null_member_scope::copy_fact_for_path(link, &null) {
                let key = key.clone();
                state.paths.insert(
                    key,
                    PathFact {
                        null: fact,
                        effective_type: false,
                    },
                );
            }
        }
        if let Some(place) = &value.place {
            Self::set_place(state, place, null);
        }
    }

    /// Card FQ-79: whether the path key `key` is rooted at `root` (`t:ID` or
    /// `g:ID`), or runs through the path `root` itself.
    fn key_through(key: &str, root: &str) -> bool {
        key == root
            || key
                .strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('^') || rest.starts_with('.'))
    }

    /// Card FQ-79: every copy link the assignment of variable `id` ends (the
    /// copy itself, or a path rooted at it).
    fn unlink_variable(state: &mut State, id: &str) {
        let tracked = format!("t:{id}");
        let untracked = format!("g:{id}");
        state.copies.retain(|copy, (key, _)| {
            copy != id && !Self::key_through(key, &tracked) && !Self::key_through(key, &untracked)
        });
    }

    /// Card FQ-79: link the tracked copy `id` to the memory path its new
    /// value was read from (`value.place`, before it is replaced).
    fn link_copy(state: &mut State, id: &str, value: &Val) {
        if let Some(Place::Path(key)) = &value.place
            && !Self::key_through(key, &format!("t:{id}"))
            && !Self::key_through(key, &format!("g:{id}"))
        {
            state
                .copies
                .insert(id.to_owned(), (key.clone(), CopyLink::Exact));
        }
    }

    /// Every path rooted at the variable `id` is forgotten (it was written).
    fn forget_rooted(&self, state: &mut State, id: &str) {
        Self::unlink_variable(state, id);
        if let Some(&formal) = self.formal_index.get(id) {
            for ((index, _, _), firsts) in &mut state.member_firsts {
                if *index == formal {
                    *firsts = firsts.iter().map(|f| f.test()).collect();
                }
            }
        }
        let root = format!("t:{id}");
        state.paths.retain(|key, _| {
            !(key == &root
                || key.starts_with(&format!("{root}^"))
                || key.starts_with(&format!("{root}.")))
        });
    }

    /// A store to memory (or a call, or an asm): every path fact is
    /// forgotten, except across a non-character scalar store, which cannot
    /// modify a pointer object (C11 6.5p7): those facts are kept, marked.
    ///
    /// Card NULL-MEMBER-INVARIANT-SCOPE (rule 14y): a non-null fact on
    /// `V->FIELD`, `V` a tracked variable pointing to a `struct TAG` whose
    /// `FIELD` is a stable member in force, is kept (every store that could
    /// make it NULL is checked), with the member's proof added.
    fn memory_written(&self, state: &mut State, wide_scalar: bool) {
        // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): a fact with a
        // memory place outside a marked message is forgotten.
        state.facts.write_memory();
        // Card FQ-79: a copy link survives a memory write only as `Kept`, for
        // a stable member in force; a scalar store ends it.
        let event = if wide_scalar {
            CopyEvent::ScalarStored
        } else {
            CopyEvent::MemoryWritten
        };
        let copies = std::mem::take(&mut state.copies)
            .into_iter()
            .filter_map(|(id, (key, link))| {
                let stable = self.stable_member_of_key(&key);
                let link = null_member_scope::copy_link_after(&link, event, stable.as_deref())?;
                Some((id, (key, link)))
            })
            .collect();
        state.copies = copies;
        if wide_scalar {
            for fact in state.paths.values_mut() {
                fact.effective_type = true;
            }
            return;
        }
        // Card NULL-MEMBER-SCOPE-ENTRY-INFERENCE: a call, asm, or store that
        // could write a pointer ends pending entry-inference for `P->FIELD`.
        for firsts in state.member_firsts.values_mut() {
            *firsts = firsts.iter().map(|f| f.test()).collect();
        }
        let kept = std::mem::take(&mut state.paths)
            .into_iter()
            .filter_map(|(key, fact)| {
                let member = self.stable_member_of_key(&key)?;
                let null = qcore_core::null_member_scope::persist(&fact.null, &member, true)?;
                Some((
                    key,
                    PathFact {
                        null,
                        effective_type: fact.effective_type,
                    },
                ))
            })
            .collect();
        state.paths = kept;
    }

    /// Card NULL-MEMBER-INVARIANT-SCOPE: the stable member in force
    /// (`TAG.FIELD`) a persistable path key names, if any.
    fn stable_member_of_key(&self, key: &str) -> Option<String> {
        let (id, field) = scope::persistable_key(key)?;
        let tag = self.pointee.get(id)?;
        self.env
            .stable
            .get(&(tag.clone(), field.to_owned()))
            .filter(|decl| decl.held.is_none())
            .map(|_| format!("{tag}.{field}"))
    }

    fn var_root(&self, id: &str) -> String {
        if self.tracked.contains(id) {
            format!("t:{id}")
        } else {
            format!("g:{id}")
        }
    }

    /// The value read from `place`.
    fn read_place(&self, place: &Place, text: &str, state: &State) -> Val {
        match place {
            Place::Var(id) => state.vars.get(id).cloned().unwrap_or_else(|| Val {
                place: Some(place.clone()),
                ..Val::of(Nullness::maybe(Source::Uninitialized(text.to_owned())))
            }),
            Place::Path(key) => {
                let (null, effective_type) = match state.paths.get(key) {
                    Some(fact) => (fact.null.clone(), fact.effective_type),
                    None => {
                        let source = if let Some(id) = key.strip_prefix("g:")
                            && !key.contains(['^', '.'])
                        {
                            if self.locals.contains(id) {
                                Source::MemoryField(text.to_owned())
                            } else {
                                Source::Global(text.to_owned())
                            }
                        } else {
                            Source::MemoryField(text.to_owned())
                        };
                        (Nullness::maybe(source), false)
                    }
                };
                let member_origin = scope::persistable_key(key).and_then(|(id, field)| {
                    let formal = *self.formal_index.get(id)?;
                    let tag = self.pointee.get(id)?;
                    let member_key = (formal, tag.clone(), field.to_owned());
                    state
                        .member_firsts
                        .contains_key(&member_key)
                        .then_some(member_key)
                });
                Val {
                    null,
                    origin: None,
                    member_origin,
                    place: Some(place.clone()),
                    null_constant: false,
                    effective_type,
                    ident: None,
                    mark: None,
                    roots: BTreeSet::new(),
                    present: None,
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Checks
    // -----------------------------------------------------------------------

    /// The check at one dereference of `value` (`node` is the dereferencing
    /// expression, `subject` the pointer expression). Returns its id.
    fn check(
        &mut self,
        node: &Value,
        check_kind: &'static str,
        subject: &Value,
        value: &Val,
        state: &mut State,
    ) -> usize {
        let id = self.site(node);
        let outcome = if !state.live {
            Outcome::Excluded
        } else {
            let decided = core::check(&value.null, state.definite);
            match (&decided, &value.null) {
                (Outcome::Proved(_) | Outcome::Moved(_), Nullness::NonNull(proofs))
                    if proofs.iter().all(
                        |p| matches!(p, Proof::Precondition(text) if text.starts_with("held: ")),
                    ) =>
                {
                    let Some(Proof::Precondition(text)) = proofs.first() else {
                        unreachable!("a non-empty proof set")
                    };
                    Outcome::Held(text.trim_start_matches("held: ").to_owned())
                }
                _ => decided,
            }
        };
        if self.recording {
            if outcome.discharged() {
                self.note_assumptions(&value.null, value.effective_type);
            }
            let record = CheckRecord {
                id,
                key: node_key(node),
                kind: check_kind,
                line: self.line(node),
                subject: render(subject),
                outcome: outcome.clone(),
            };
            self.record_check(record);
        }
        if state.live {
            if let Some(formal) = value.origin {
                state.firsts[formal] = state.firsts[formal]
                    .iter()
                    .map(|f| f.dereference())
                    .collect();
            }
            if check_kind != "call-precondition"
                && let Some(member) = &value.member_origin
                && let Some(firsts) = state.member_firsts.get_mut(member)
            {
                *firsts = firsts.iter().map(|f| f.dereference()).collect();
            }
            if value.place.is_some() || value.ident.is_some() {
                let after = core::after_dereference(&value.null, id);
                Self::set_value(state, value, after);
            }
        }
        id
    }

    /// Record a check reached once more: a check reached twice keeps its
    /// worse outcome.
    pub(super) fn record_check(&mut self, record: CheckRecord) {
        match self.checks.get_mut(&record.id) {
            Some(existing) if existing.outcome != record.outcome => {
                existing.outcome = worse(&existing.outcome, &record.outcome);
            }
            Some(_) => {}
            None => {
                self.checks.insert(record.id, record);
            }
        }
    }

    fn note_assumptions(&mut self, null: &Nullness, effective_type: bool) {
        if let Nullness::NonNull(proofs) = null {
            for proof in proofs {
                match proof {
                    // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): a
                    // check resting on a well-formed mark.
                    Proof::NonNullResult(name) if name.starts_with("wellformed:") => {
                        self.assumptions
                            .insert(super::conditional::PREMISE.to_owned());
                    }
                    Proof::Asserted(line) => {
                        self.assumptions.insert(format!(
                            "asserted: the assertion at line {line} holds (NDEBUG absent, as in the analysed text)"
                        ));
                    }
                    Proof::NonNullResult(name) if name.starts_with("declared:") => {
                        self.assumptions
                            .insert(format!("{name}: a non-null result (resource contract)"));
                    }
                    Proof::NonNullResult(name) if name.starts_with("member:") => {
                        self.assumptions.insert(format!(
                            "declared-{name}: a non-null member (nonnull_member; every analysed store checked, construction premised)"
                        ));
                    }
                    Proof::NonNullResult(name) if name.starts_with("declared-result:") => {
                        self.assumptions.insert(format!(
                            "{name}: a non-null result (nonnull_result; checked against the analysed bodies)"
                        ));
                    }
                    // Card NULL-MEMBER-INVARIANT-SCOPE (rule 14y): a fact
                    // kept across a call or a store by a stable member. The
                    // label names the fact kind, kept byte for byte by card
                    // NONNULL-MEMBER-UNIFIED-QUALIFIER (the clause is
                    // `nonnull_member(TAG, FIELD) where quant #scope
                    // [[stable]]`).
                    Proof::NonNullResult(name) if name.starts_with("stable:") => {
                        self.assumptions.insert(format!(
                            "{name}: a non-null member kept (nonnull_member_stable; every store to an existing object checked, whole-object writes premised)"
                        ));
                        self.consulted.insert(name.clone());
                    }
                    _ => {}
                }
            }
            if effective_type {
                self.assumptions.insert(
                    "effective-type: a non-character scalar store does not modify a pointer object (C11 6.5p7)".into(),
                );
            }
        }
    }

    /// A NULL test of `value` on both arms.
    fn refine(&mut self, value: &Val, state: State, proof: Proof) -> (State, State) {
        let mut on_true = state.clone().not_definite();
        let mut on_false = state.not_definite();
        if let Some(formal) = value.origin {
            for arm in [&mut on_true, &mut on_false] {
                if arm.live {
                    arm.firsts[formal] = arm.firsts[formal].iter().map(|f| f.test()).collect();
                }
            }
        }
        if let Some(member) = &value.member_origin {
            for arm in [&mut on_true, &mut on_false] {
                if arm.live
                    && let Some(firsts) = arm.member_firsts.get_mut(member)
                {
                    *firsts = firsts.iter().map(|f| f.test()).collect();
                }
            }
        }
        // An arm the value contradicts is infeasible whether or not the walk
        // can name where the value lives.
        match core::refine(&value.null, true, proof.clone()) {
            Some(null) => Self::set_value(&mut on_true, value, null),
            None => on_true.live = false,
        }
        self.cond_present(value, &mut on_true);
        match core::refine(&value.null, false, proof) {
            Some(null) => Self::set_value(&mut on_false, value, null),
            None => on_false.live = false,
        }
        (on_true, on_false)
    }

    // -----------------------------------------------------------------------
    // Expressions
    // -----------------------------------------------------------------------

    /// The place an lvalue designates, after the checks its evaluation makes.
    fn lvalue(&mut self, node: &Value, state: &mut State) -> Option<Place> {
        let node = strip(node);
        match kind(node) {
            "DeclRefExpr" => {
                let decl = &node["referencedDecl"];
                let id = decl["id"].as_str()?;
                match decl["kind"].as_str() {
                    Some("VarDecl" | "ParmVarDecl") => {
                        if self.tracked.contains(id) {
                            Some(Place::Var(id.to_owned()))
                        } else {
                            Some(Place::Path(format!("g:{id}")))
                        }
                    }
                    _ => None,
                }
            }
            "MemberExpr" => {
                let base = kids(node).next()?;
                let field = node["name"].as_str().unwrap_or("?");
                if node["isArrow"] == true {
                    let value = self.eval(base, state);
                    self.check(node, "member-access", base, &value, state);
                    value
                        .place
                        .as_ref()
                        .map(|place| Place::Path(format!("{}^.{field}", self.place_key(place))))
                } else {
                    let place = self.lvalue(base, state)?;
                    Some(Place::Path(format!("{}.{field}", self.place_key(&place))))
                }
            }
            "UnaryOperator" if node["opcode"] == "*" => {
                let operand = kids(node).next()?;
                let value = self.eval(operand, state);
                self.check(node, "dereference", operand, &value, state);
                value
                    .place
                    .as_ref()
                    .map(|place| Place::Path(format!("{}^", self.place_key(place))))
            }
            "ArraySubscriptExpr" => {
                self.element(node, state);
                None
            }
            // C11 6.5.1.1: only the selected association is evaluated.
            "GenericSelectionExpr" => match selected_association(node) {
                Some(selected) => self.lvalue(selected, state),
                None => {
                    self.reason("null-unsupported-form: GenericSelectionExpr".into());
                    None
                }
            },
            _ => {
                self.eval(node, state);
                None
            }
        }
    }

    fn place_key(&self, place: &Place) -> String {
        match place {
            Place::Var(id) => self.var_root(id),
            Place::Path(key) => key.clone(),
        }
    }

    /// `E1[E2]`: the pointer operand is dereferenced, unless it is an array
    /// object's decay, whose storage is then reached as an lvalue.
    fn element(&mut self, node: &Value, state: &mut State) {
        let parts = kids(node).collect::<Vec<_>>();
        let (Some(first), Some(second)) = (parts.first(), parts.get(1)) else {
            self.reason("null-unsupported-form: ArraySubscriptExpr".into());
            return;
        };
        let (base, index) = if is_pointer(ty(strip(first))) || !is_pointer(ty(strip(second))) {
            (*first, *second)
        } else {
            (*second, *first)
        };
        let stripped = strip(base);
        if kind(stripped) == "ImplicitCastExpr" && stripped["castKind"] == "ArrayToPointerDecay" {
            if let Some(array) = kids(stripped).next() {
                self.lvalue(array, state);
            }
            self.eval(index, state);
            return;
        }
        let value = self.eval(base, state);
        self.eval(index, state);
        // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): a marked array
        // under a positive count.
        let value = self.cond_array_base(value, state);
        self.check(node, "element-access", base, &value, state);
    }

    /// `&operand`.
    fn address_of(&mut self, operand: &Value, state: &mut State) -> Val {
        let operand = strip(operand);
        match kind(operand) {
            "MemberExpr" => {
                let Some(base) = kids(operand).next() else {
                    return Val::address();
                };
                if operand["isArrow"] == true {
                    // Forming `&B->G` is not a dereference of `B` (decision 1).
                    self.eval(base, state).offset()
                } else {
                    self.address_of(base, state).offset()
                }
            }
            "ArraySubscriptExpr" => {
                let parts = kids(operand).collect::<Vec<_>>();
                let (Some(first), Some(second)) = (parts.first(), parts.get(1)) else {
                    return Val::address();
                };
                let (base, index) =
                    if is_pointer(ty(strip(first))) || !is_pointer(ty(strip(second))) {
                        (*first, *second)
                    } else {
                        (*second, *first)
                    };
                let value = self.eval(base, state).offset();
                self.eval(index, state);
                value
            }
            "UnaryOperator" if operand["opcode"] == "*" => match kids(operand).next() {
                Some(inner) => self.eval(inner, state),
                None => Val::address(),
            },
            "DeclRefExpr" | "CompoundLiteralExpr" | "StringLiteral" | "PredefinedExpr" => {
                if kind(operand) == "CompoundLiteralExpr" {
                    for child in kids(operand) {
                        self.eval(child, state);
                    }
                }
                Val::address()
            }
            _ => {
                self.eval(operand, state);
                Val::address()
            }
        }
    }

    /// The value read from an lvalue.
    fn read(&mut self, node: &Value, state: &mut State) -> Val {
        self.read_as(node, false, state)
    }

    /// The value read from an lvalue, a pointer when its type or the
    /// reading conversion's type is one.
    fn read_as(&mut self, node: &Value, pointer: bool, state: &mut State) -> Val {
        let pointer = pointer || is_pointer(ty(node));
        let place = self.lvalue(node, state);
        if !pointer {
            return Val::scalar();
        }
        // Card NULL-CANDIDATE-TRIAGE (rule 14t): a declared non-null member
        // read with no fact of its own on the path.
        let member = self.declared_member(node);
        let unfacted = match &place {
            Some(Place::Path(key)) => !state.paths.contains_key(key),
            Some(Place::Var(_)) => false,
            None => true,
        };
        if let Some(member) = member
            && unfacted
        {
            self.consulted.insert(format!("member:{member}"));
            let value = Val {
                place,
                ..Val::of(Nullness::proved(Proof::NonNullResult(format!(
                    "member:{member}"
                ))))
            };
            return self.cond_read(node, value, state);
        }
        let value = match place {
            Some(place) => self.read_place(&place, &render(node), state),
            None => Val::of(Nullness::maybe(Source::MemoryField(render(node)))),
        };
        // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): a member or
        // element of a marked message.
        self.cond_read(node, value, state)
    }

    /// Card NULL-CANDIDATE-TRIAGE: the declared member (`TAG.FIELD`, in
    /// force) a member access names, if any.
    fn declared_member(&self, node: &Value) -> Option<String> {
        let node = strip(node);
        if kind(node) != "MemberExpr" {
            return None;
        }
        let field = node["name"].as_str()?;
        let base = kids(node).next()?;
        let tag = record_tag(self.env.unit, ty(base), node["isArrow"] == true)?;
        let key = (tag, field.to_owned());
        self.env
            .members
            .get(&key)
            .filter(|m| m.held.is_none())
            .map(|_| format!("{}.{}", key.0, key.1))
    }

    /// Card NULL-CANDIDATE-TRIAGE: record a store of `value` to the declared
    /// member `member` at `node`, of kind `store_kind` (card FQ-64: a
    /// whole-object write is examined and never proved, as for rule 14x).
    fn member_store(
        &mut self,
        node: &Value,
        member: String,
        store_kind: &'static str,
        value: &Nullness,
        state: &State,
    ) {
        if !self.recording || !state.live {
            return;
        }
        let id = self.site(node);
        let outcome = if store_kind == WHOLE_OBJECT {
            Outcome::Candidate(BTreeSet::from([Source::Other(
                "a whole-object write".into(),
            )]))
        } else {
            core::check(value, false)
        };
        let sources = match &outcome {
            Outcome::Candidate(sources) => sources.iter().map(Source::render).collect(),
            _ => Vec::new(),
        };
        let relies = self.stable_relies(value);
        let record = MemberStore {
            member: member.clone(),
            function: self.function.clone(),
            line: self.line(node),
            kind: store_kind,
            outcome: outcome.class(),
            sources,
            relies,
        };
        // A store reached twice keeps its worse record: a discharged one
        // never replaces a recorded failure.
        match self.member_stores.get_mut(&(id, member.clone())) {
            Some(_) if outcome.discharged() => {}
            Some(existing) => *existing = record,
            None => {
                self.member_stores.insert((id, member), record);
            }
        }
    }

    /// Card NULL-MEMBER-INVARIANT-SCOPE: the withdrawable declarations a
    /// value's proof rests on (a stable member is also a dependency of the
    /// row; the others are recorded where they were read).
    fn stable_relies(&mut self, null: &Nullness) -> Vec<String> {
        let Nullness::NonNull(proofs) = null else {
            return Vec::new();
        };
        // A store's proof resting on a declaration the fold may withdraw
        // (a stable member, a declared member, a declared result).
        let relies = proofs
            .iter()
            .filter_map(|proof| match proof {
                Proof::NonNullResult(name)
                    if name.starts_with("stable:") || name.starts_with("member:") =>
                {
                    Some(name.clone())
                }
                Proof::NonNullResult(name) => name
                    .strip_prefix("declared-result:")
                    .map(|f| format!("result:{f}")),
                _ => None,
            })
            .collect::<Vec<_>>();
        if self.recording {
            self.consulted.extend(
                relies
                    .iter()
                    .filter(|name| name.starts_with("stable:"))
                    .cloned(),
            );
        }
        relies
    }

    /// Card NULL-MEMBER-INVARIANT-SCOPE: the stable member (`TAG.FIELD`,
    /// in force) a member access names, if any.
    fn stable_member(&self, node: &Value) -> Option<String> {
        let node = strip(node);
        if kind(node) != "MemberExpr" || self.env.stable.is_empty() {
            return None;
        }
        let field = node["name"].as_str()?;
        let base = kids(node).next()?;
        let tag = record_tag(self.env.unit, ty(base), node["isArrow"] == true)?;
        let key = (tag, field.to_owned());
        self.env
            .stable
            .get(&key)
            .filter(|m| m.held.is_none())
            .map(|_| format!("{}.{}", key.0, key.1))
    }

    /// Card NULL-MEMBER-ENCLOSING-OBJECT-WRITES: the `struct TAG` records
    /// held by value (directly or transitively, arrays, unions and anonymous
    /// nested records included) by a record type spelling, together with
    /// whether any record or field along the closure had an unreadable
    /// layout (fail-closed). `None` when `spelled` is definitely not a record
    /// by value (pointer, scalar, enumeration).
    fn enclosed_records_of(&self, spelled: &str) -> Option<EnclosedRecords> {
        match field_record(self.env.unit, spelled) {
            FieldRecord::NotRecord => None,
            FieldRecord::Unreadable => Some(EnclosedRecords {
                tags: BTreeSet::new(),
                unreadable: true,
            }),
            FieldRecord::Record(root) => Some(enclosed_records(self.env.unit, root)),
        }
    }

    /// Card NULL-MEMBER-INVARIANT-SCOPE & NULL-MEMBER-ENCLOSING-OBJECT-WRITES:
    /// the stable members (in force) of every `struct TAG` in `tags`.
    fn stable_fields_of_tags(&self, tags: &BTreeSet<String>) -> Vec<String> {
        if self.env.stable.is_empty() || tags.is_empty() {
            return Vec::new();
        }
        self.env
            .stable
            .iter()
            .filter(|((t, _), m)| tags.contains(t) && m.held.is_none())
            .map(|((t, f), _)| format!("{t}.{f}"))
            .collect()
    }

    /// Card FQ-64 & NULL-MEMBER-ENCLOSING-OBJECT-WRITES: rule 14t's declared
    /// members (in force) of every `struct TAG` in `tags`.
    fn declared_fields_of_tags(&self, tags: &BTreeSet<String>) -> Vec<String> {
        if self.env.members.is_empty() || tags.is_empty() {
            return Vec::new();
        }
        self.env
            .members
            .iter()
            .filter(|((t, _), m)| tags.contains(t) && m.held.is_none())
            .map(|((t, f), _)| format!("{t}.{f}"))
            .collect()
    }

    /// Card FQ-64: whether the unit completes a record carrying a declared
    /// or stable member in force (only then are untyped writes sized).
    fn sizes_untyped_writes(&self) -> bool {
        let completes = |tag: &String| self.env.unit.records.contains_key(tag);
        self.env
            .members
            .iter()
            .any(|((t, _), m)| m.held.is_none() && completes(t))
            || self
                .env
                .stable
                .iter()
                .any(|((t, _), m)| m.held.is_none() && completes(t))
    }

    /// Card NULL-MEMBER-INVARIANT-SCOPE (rule 14x): record a store of
    /// `value` to the stable member `member` at `node`, of kind `kind`.
    fn stable_store(
        &mut self,
        node: &Value,
        member: String,
        store_kind: &'static str,
        value: &Nullness,
        state: &State,
    ) {
        if !self.recording || !state.live {
            return;
        }
        let id = self.site(node);
        let outcome = if store_kind == WHOLE_OBJECT {
            Outcome::Candidate(BTreeSet::from([Source::Other(
                "a whole-object write".into(),
            )]))
        } else {
            core::check(value, false)
        };
        let sources = match &outcome {
            Outcome::Candidate(sources) => sources.iter().map(Source::render).collect(),
            _ => Vec::new(),
        };
        let relies = self.stable_relies(value);
        let record = StableStore {
            member: member.clone(),
            function: self.function.clone(),
            line: self.line(node),
            kind: store_kind,
            outcome: outcome.class(),
            sources,
            relies,
        };
        match self.stable_stores.get_mut(&(id, member.clone())) {
            Some(_) if outcome.discharged() => {}
            Some(existing) => *existing = record,
            None => {
                self.stable_stores.insert((id, member), record);
            }
        }
    }

    /// Store `value` to the place `lhs` designates.
    fn store(&mut self, lhs: &Value, place: Option<Place>, value: &Val, state: &mut State) {
        // Card NULL-COUNT-GUARD (rule 105): a write kills the written
        // variable's count facts.
        if let Some(id) = count_guard::written_variable(lhs) {
            state.counts.forget(id);
            state.int_consts.forget(id);
        }
        // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): the facts and
        // marks the store invalidates.
        self.cond_store(lhs, place.as_ref(), state);
        let mut declared_assigned = false;
        let mut stable_assigned = false;
        if let Some(member) = self.declared_member(lhs) {
            let at = strip(lhs);
            self.member_store(at, member, "assignment", &value.null, state);
            declared_assigned = true;
        }
        // Card NULL-MEMBER-INVARIANT-SCOPE (rule 14x): a store to a stable
        // member of an existing object.
        if let Some(member) = self.stable_member(lhs) {
            let at = strip(lhs);
            self.stable_store(at, member, "assignment", &value.null, state);
            stable_assigned = true;
        }
        if !is_pointer(ty(lhs))
            && (!declared_assigned || !stable_assigned)
            && let Some(enclosed) = self.enclosed_records_of(ty(lhs))
        {
            let at = strip(lhs);
            let mut attributed = false;
            if !declared_assigned {
                // Card FQ-64 & NULL-MEMBER-ENCLOSING-OBJECT-WRITES: a struct
                // assignment of a record carrying a declared member (directly
                // or transitively by value) is a whole-object store of each.
                for member in self.declared_fields_of_tags(&enclosed.tags) {
                    self.member_store(at, member, WHOLE_OBJECT, &value.null, state);
                    attributed = true;
                }
            }
            if !stable_assigned {
                for member in self.stable_fields_of_tags(&enclosed.tags) {
                    self.stable_store(at, member, WHOLE_OBJECT, &value.null, state);
                    attributed = true;
                }
            }
            if enclosed.unreadable
                && !attributed
                && self.recording
                && state.live
                && self.sizes_untyped_writes()
            {
                let id = self.site(at);
                let record = UntypedWrite {
                    function: self.function.clone(),
                    line: self.line(at),
                    callee: "assignment".to_owned(),
                    destination: ty(lhs).trim().to_owned(),
                };
                self.untyped_writes.entry(id).or_insert(record);
            }
        }
        match place {
            Some(Place::Var(id)) => {
                self.forget_rooted(state, &id);
                if is_pointer(ty(lhs)) {
                    // Card FQ-79: `C = V->FIELD` links the copy to the path.
                    Self::link_copy(state, &id, value);
                    let mut stored = value.clone();
                    stored.place = Some(Place::Var(id.clone()));
                    stored.null_constant = false;
                    if stored.ident.is_none() {
                        stored.ident = Some(self.site(lhs));
                    }
                    state.vars.insert(id, stored);
                }
            }
            Some(Place::Path(key)) => {
                self.memory_written(state, ast::is_wide_scalar(ty(lhs)));
                // Card FQ-79: assigning the path (or the object holding it)
                // ends every link to it.
                state
                    .copies
                    .retain(|_, (linked, _)| !Self::key_through(linked, &key));
                if is_pointer(ty(lhs)) {
                    state.paths.insert(
                        key,
                        PathFact {
                            null: value.null.clone(),
                            effective_type: false,
                        },
                    );
                }
            }
            None => self.memory_written(state, ast::is_wide_scalar(ty(lhs))),
        }
    }

    pub(super) fn eval(&mut self, node: &Value, state: &mut State) -> Val {
        match kind(node) {
            "ParenExpr" | "ConstantExpr" | "ExprWithCleanups" | "OpaqueValueExpr" => {
                match kids(node).next() {
                    Some(inner) => self.eval(inner, state),
                    None => Val::scalar(),
                }
            }
            "ImplicitCastExpr" | "CStyleCastExpr" | "BuiltinBitCastExpr" => self.cast(node, state),
            "DeclRefExpr" => match node["referencedDecl"]["kind"].as_str() {
                Some("FunctionDecl") => Val::address(),
                Some("VarDecl" | "ParmVarDecl") => self.read(node, state),
                _ => Val::scalar(),
            },
            "IntegerLiteral" => {
                let mut value = Val::scalar();
                value.null_constant = node["value"].as_str() == Some("0");
                value
            }
            "CharacterLiteral" | "FloatingLiteral" | "ImaginaryLiteral" | "FixedPointLiteral" => {
                Val::scalar()
            }
            "StringLiteral" | "PredefinedExpr" | "AddrLabelExpr" => Val::address(),
            "UnaryOperator" => self.unary(node, state),
            "BinaryOperator" => self.binary(node, state),
            "CompoundAssignOperator" => {
                let mut parts = kids(node);
                let (Some(lhs), Some(rhs)) = (parts.next(), parts.next()) else {
                    return Val::scalar();
                };
                let current = self.read_for_update(lhs, state);
                self.eval(rhs, state);
                let place = current.1;
                let updated = if is_pointer(ty(lhs)) {
                    current.0.offset()
                } else {
                    Val::scalar()
                };
                self.store(lhs, place, &updated, state);
                updated
            }
            "ConditionalOperator" => {
                let parts = kids(node).collect::<Vec<_>>();
                let [condition, yes, no] = parts.as_slice() else {
                    self.reason("null-unsupported-form: ConditionalOperator".into());
                    return Val::scalar();
                };
                let (mut on_true, mut on_false) = self.condition(
                    condition,
                    state.clone(),
                    Proof::Tested(self.line(condition)),
                );
                let a = self.eval(yes, &mut on_true);
                let b = self.eval(no, &mut on_false);
                *state = on_true.join(&on_false);
                match (on_true.live, on_false.live) {
                    (true, false) => a,
                    (false, true) => b,
                    _ => a.join(&b),
                }
            }
            "BinaryConditionalOperator" => {
                let parts = kids(node).collect::<Vec<_>>();
                let (Some(common), Some(no)) = (parts.first(), parts.last()) else {
                    return Val::scalar();
                };
                let value = self.eval(common, state);
                let (on_true, mut on_false) =
                    self.refine(&value, state.clone(), Proof::Tested(self.line(common)));
                let kept = match core::refine(&value.null, true, Proof::Tested(self.line(common))) {
                    Some(null) => Val {
                        null,
                        ..value.clone()
                    },
                    None => value.clone(),
                };
                let b = self.eval(no, &mut on_false);
                *state = on_true.join(&on_false);
                match (on_true.live, on_false.live) {
                    (true, false) => kept,
                    (false, true) => b,
                    _ => kept.join(&b),
                }
            }
            "CallExpr" => self.call(node, state),
            "MemberExpr" | "ArraySubscriptExpr" => {
                // An lvalue in a value position (a discarded `p->f;`): its
                // evaluation is what checks.
                self.read(node, state)
            }
            "UnaryExprOrTypeTraitExpr" | "OffsetOfExpr" | "TypeTraitExpr" => Val::scalar(),
            // C11 6.5.1.1: only the selected association is evaluated.
            "GenericSelectionExpr" => match selected_association(node) {
                Some(selected) => self.eval(selected, state),
                None => {
                    self.reason("null-unsupported-form: GenericSelectionExpr".into());
                    Val::of(Nullness::maybe(Source::Other("generic-selection".into())))
                }
            },
            "MaterializeTemporaryExpr" => match kids(node).next() {
                Some(inner) => self.eval(inner, state),
                None => Val::scalar(),
            },
            // A type is never evaluated (a `typeof` operand, a trait's types).
            kind_name if kind_name.ends_with("Type") => Val::scalar(),
            "InitListExpr" if self.declared_record(node).is_some() => {
                self.record_initializer(node, state);
                Val::scalar()
            }
            "InitListExpr"
            | "ParenListExpr"
            | "DesignatedInitExpr"
            | "ShuffleVectorExpr"
            | "ConvertVectorExpr"
            | "ExtVectorElementExpr" => {
                for child in kids(node) {
                    self.eval(child, state);
                }
                Val::scalar()
            }
            "ImplicitValueInitExpr" | "NoInitExpr" | "ArrayInitIndexExpr" => Val::scalar(),
            "CompoundLiteralExpr" => {
                for child in kids(node) {
                    self.eval(child, state);
                }
                Val::scalar()
            }
            "StmtExpr" => {
                let Some(body) = kids(node).next() else {
                    return Val::scalar();
                };
                let parts = kids(body).collect::<Vec<_>>();
                let Some((last, rest)) = parts.split_last() else {
                    return Val::scalar();
                };
                let mut current = state.clone();
                for part in rest {
                    current = self.stmt(part, current);
                }
                let value = if is_expression(last) {
                    self.eval(last, &mut current)
                } else {
                    current = self.stmt(last, current);
                    Val::scalar()
                };
                *state = current;
                value
            }
            "VAArgExpr" => {
                for child in kids(node) {
                    self.eval(child, state);
                }
                Val::of(Nullness::maybe(Source::Other("va_arg".into())))
            }
            "AtomicExpr" => {
                let parts = kids(node).collect::<Vec<_>>();
                if let Some(pointer) = parts.first() {
                    let value = self.eval(pointer, state);
                    self.check(node, "atomic-access", pointer, &value, state);
                }
                for part in parts.iter().skip(1) {
                    self.eval(part, state);
                }
                self.memory_written(state, false);
                if is_pointer(ty(node)) {
                    Val::of(Nullness::maybe(Source::MemoryField(render(node))))
                } else {
                    Val::scalar()
                }
            }
            other => {
                self.reason(format!("null-unsupported-form: {other}"));
                for child in kids(node) {
                    self.eval(child, state);
                }
                Val::of(Nullness::maybe(Source::Other(other.to_owned())))
            }
        }
    }

    /// Card NULL-CANDIDATE-TRIAGE: the declared members of the struct an
    /// initializer list builds, if it builds one with any.
    fn declared_record(&self, node: &Value) -> Option<String> {
        let tag = record_tag(self.env.unit, ty(node), false)?;
        (self
            .env
            .members
            .iter()
            .any(|((t, _), m)| *t == tag && m.held.is_none())
            || self
                .env
                .stable
                .iter()
                .any(|((t, _), m)| *t == tag && m.held.is_none()))
        .then_some(tag)
    }

    /// Card NULL-CANDIDATE-TRIAGE: an initializer list of a struct with a
    /// declared member stores each initializer (an omitted one is zero, a
    /// null store); a list the walk cannot attribute to the members is a
    /// store not proved.
    fn record_initializer(&mut self, node: &Value, state: &mut State) {
        let Some(tag) = record_tag(self.env.unit, ty(node), false) else {
            return;
        };
        let values = kids(node)
            .map(|child| (child, self.eval(child, state)))
            .collect::<Vec<_>>();
        let fields = self.env.unit.records.get(&tag).cloned();
        let declared = self
            .env
            .members
            .iter()
            .filter(|((t, _), m)| *t == tag && m.held.is_none())
            .map(|((_, f), _)| f.clone())
            .collect::<Vec<_>>();
        for field in declared {
            let member = format!("{tag}.{field}");
            let stored = fields
                .as_ref()
                .filter(|fields| fields.len() == values.len())
                .and_then(|fields| fields.iter().position(|f| *f == field))
                .and_then(|index| values.get(index));
            let null = match stored {
                Some((child, _)) if matches!(kind(child), "ImplicitValueInitExpr") => {
                    Nullness::Null
                }
                Some((_, value)) => value.null.clone(),
                None => Nullness::maybe(Source::Other("an initializer list".into())),
            };
            self.member_store(node, member, "initializer", &null, state);
        }
        // Card NULL-MEMBER-INVARIANT-SCOPE (rule 14x): an initializer list
        // writes a fresh object: each stable member's store is recorded and
        // exempt (it cannot make an existing object's member NULL).
        let stable = self
            .env
            .stable
            .iter()
            .filter(|((t, _), m)| *t == tag && m.held.is_none())
            .map(|((_, f), _)| f.clone())
            .collect::<Vec<_>>();
        for field in stable {
            let member = format!("{tag}.{field}");
            let stored = fields
                .as_ref()
                .filter(|fields| fields.len() == values.len())
                .and_then(|fields| fields.iter().position(|f| *f == field))
                .and_then(|index| values.get(index));
            let null = match stored {
                Some((child, _)) if matches!(kind(child), "ImplicitValueInitExpr") => {
                    Nullness::Null
                }
                Some((_, value)) => value.null.clone(),
                None => Nullness::maybe(Source::Other("an initializer list".into())),
            };
            self.stable_store(node, member, "initializer", &null, state);
        }
    }

    /// Read an lvalue that is about to be written (`++`, `+=`): its place and
    /// current value.
    fn read_for_update(&mut self, lhs: &Value, state: &mut State) -> (Val, Option<Place>) {
        let place = self.lvalue(lhs, state);
        // Card NULL-CANDIDATE-TRIAGE: a declared member's current value.
        if let Some(member) = self.declared_member(lhs)
            && let Some(Place::Path(key)) = &place
            && !state.paths.contains_key(key)
        {
            self.consulted.insert(format!("member:{member}"));
            let value = Val {
                place: place.clone(),
                ..Val::of(Nullness::proved(Proof::NonNullResult(format!(
                    "member:{member}"
                ))))
            };
            return (value, place);
        }
        let value = match (&place, is_pointer(ty(lhs))) {
            (Some(place), true) => self.read_place(place, &render(lhs), state),
            _ => Val::scalar(),
        };
        (value, place)
    }

    fn cast(&mut self, node: &Value, state: &mut State) -> Val {
        let Some(operand) = kids(node).next() else {
            return Val::scalar();
        };
        match node["castKind"].as_str() {
            Some("LValueToRValue") => self.read_as(operand, is_pointer(ty(node)), state),
            Some("ArrayToPointerDecay") => {
                // Forming the address of an array's first element reads no
                // pointer; an array member of `B->` is `&B->G` (decision 1).
                let array = strip(operand);
                if kind(array) == "MemberExpr"
                    && array["isArrow"] == true
                    && let Some(base) = kids(array).next()
                {
                    return self.eval(base, state).offset();
                }
                if kind(array) == "MemberExpr" {
                    return self.address_of(array, state);
                }
                if kind(array) == "UnaryOperator" && array["opcode"] == "*" {
                    return self.address_of(array, state);
                }
                if kind(array) == "ArraySubscriptExpr" {
                    return self.address_of(array, state);
                }
                if matches!(kind(array), "CompoundLiteralExpr" | "StmtExpr" | "CallExpr") {
                    self.eval(array, state);
                }
                Val::address()
            }
            Some("FunctionToPointerDecay" | "BuiltinFnToFnPtr") => {
                self.eval(operand, state);
                Val::address()
            }
            Some("NullToPointer") => {
                self.eval(operand, state);
                Val {
                    null_constant: true,
                    ..Val::of(Nullness::Null)
                }
            }
            Some("IntegralToPointer") => {
                let value = self.eval(operand, state);
                if value.null_constant {
                    Val {
                        null_constant: true,
                        ..Val::of(Nullness::Null)
                    }
                } else {
                    Val::of(Nullness::maybe(Source::Other("integer-to-pointer".into())))
                }
            }
            Some("BitCast" | "NoOp" | "AddressSpaceConversion") => {
                let value = self.eval(operand, state);
                if is_pointer(ty(node)) {
                    value
                } else {
                    Val::scalar()
                }
            }
            _ => {
                let value = self.eval(operand, state);
                if is_pointer(ty(node)) {
                    value
                } else {
                    Val {
                        null_constant: value.null_constant,
                        ..Val::scalar()
                    }
                }
            }
        }
    }

    fn unary(&mut self, node: &Value, state: &mut State) -> Val {
        let Some(operand) = kids(node).next() else {
            return Val::scalar();
        };
        match node["opcode"].as_str().unwrap_or("") {
            "*" => self.read(node, state),
            "&" => self.address_of(operand, state),
            "++" | "--" => {
                let (current, place) = self.read_for_update(operand, state);
                let updated = if is_pointer(ty(operand)) {
                    current.offset()
                } else {
                    Val::scalar()
                };
                self.store(operand, place, &updated, state);
                if node["isPostfix"] == true {
                    Val {
                        place: None,
                        ..current
                    }
                } else {
                    updated
                }
            }
            "__extension__" => self.eval(operand, state),
            _ => {
                self.eval(operand, state);
                Val::scalar()
            }
        }
    }

    fn binary(&mut self, node: &Value, state: &mut State) -> Val {
        let mut parts = kids(node);
        let (Some(lhs), Some(rhs)) = (parts.next(), parts.next()) else {
            return Val::scalar();
        };
        match node["opcode"].as_str().unwrap_or("") {
            "=" => {
                let place = self.lvalue(lhs, state);
                let value = self.eval(rhs, state);
                let rhs_const =
                    short_circuit::const_int(rhs, &state.int_consts, &self.env.unit.enum_values);
                self.store(lhs, place.clone(), &value, state);
                if let Some(id) = count_guard::written_variable(lhs)
                    && let Some(decl_ty) = self.int_locals.get(id)
                    && let Some(const_val) = rhs_const
                    && short_circuit::fits_type(const_val, decl_ty)
                {
                    state.int_consts.set(id.to_owned(), const_val);
                }
                // The assignment's value is its left operand's after the store
                // (C11 6.5.16p3): a test of `(p = f()) != NULL` tests `p`.
                let readable = match &place {
                    Some(Place::Var(id)) => state.vars.contains_key(id),
                    Some(Place::Path(key)) => state.paths.contains_key(key),
                    None => false,
                };
                Val {
                    place: if readable && is_pointer(ty(lhs)) {
                        place
                    } else {
                        None
                    },
                    null_constant: false,
                    ..value
                }
            }
            "," => {
                self.eval(lhs, state);
                self.eval(rhs, state)
            }
            "&&" | "||" => {
                let (on_true, on_false) =
                    self.condition(node, state.clone(), Proof::Tested(self.line(node)));
                *state = on_true.join(&on_false);
                Val::scalar()
            }
            "+" | "-" => {
                let left = self.eval(lhs, state);
                let right = self.eval(rhs, state);
                if is_pointer(ty(node)) {
                    if is_pointer(ty(lhs)) {
                        left.offset()
                    } else {
                        right.offset()
                    }
                } else {
                    Val::scalar()
                }
            }
            _ => {
                self.eval(lhs, state);
                self.eval(rhs, state);
                Val::scalar()
            }
        }
    }

    /// Card NULL-MEMBER-INVARIANT-SCOPE (rule 14z): the caller's check of
    /// one scope entry: the actual's `FIELD`, read from the caller's facts
    /// (a tracked actual's path, a memory path's own), must be non-null.
    fn scope_obligation(
        &mut self,
        callee: &str,
        held: &Option<String>,
        entry: &super::scope::ScopeEntry,
        arguments: &[&Value],
        values: &[Val],
        state: &mut State,
    ) {
        let (Some(argument), Some(value)) =
            (arguments.get(entry.position), values.get(entry.position))
        else {
            return;
        };
        let text = format!("{}->{}", render(argument), entry.field);
        let place = match &value.place {
            Some(Place::Var(id)) => Some(Place::Path(format!(
                "{}^.{}",
                self.var_root(id),
                entry.field
            ))),
            Some(Place::Path(key)) => Some(Place::Path(format!("{key}^.{}", entry.field))),
            None => None,
        };
        let member = match &place {
            Some(place) => self.read_place(place, &text, state),
            None => Val::of(Nullness::maybe(Source::MemoryField(text.clone()))),
        };
        let at = serde_json::json!({
            "id": format!("{}#scope:{}", node_key(argument), entry.field),
            "o": argument["o"],
        });
        let mut probe = state.clone();
        let check_id = self.check(&at, "call-precondition", argument, &member, &mut probe);
        if let Some(hold) = held {
            if self.recording
                && let Some(record) = self.checks.get_mut(&check_id)
                && !record.outcome.discharged()
                && record.outcome != Outcome::Excluded
            {
                record.outcome = Outcome::Held(hold.clone());
            }
        } else {
            *state = probe;
        }
        if self.recording
            && let Some(record) = self.checks.get_mut(&check_id)
        {
            record.subject = format!("{text} at `{callee}` {}", entry.text);
        }
    }

    fn call(&mut self, node: &Value, state: &mut State) -> Val {
        let parts = kids(node).collect::<Vec<_>>();
        let Some((callee, arguments)) = parts.split_first() else {
            return Val::scalar();
        };
        let name = callee_name(node);
        if let Some(arg_index) = name
            .as_deref()
            .and_then(crate::value_identity_builtins::result_arg_index)
        {
            let mut result = None;
            for (idx, arg) in arguments.iter().enumerate() {
                let value = self.eval(arg, state);
                if idx == arg_index {
                    result = Some(value);
                }
            }
            return result.unwrap_or_else(Val::scalar);
        }
        if matches!(
            name.as_deref(),
            Some(
                "__builtin_constant_p"
                    | "__builtin_object_size"
                    | "__builtin_dynamic_object_size"
                    | "__builtin_classify_type"
            )
        ) {
            return Val::scalar();
        }
        if name.is_none() {
            // An indirect call: its callee expression is evaluated (a
            // `s->cb` dereferences `s`); the function pointer itself is not
            // checked (a registered residual, counted on the row).
            self.eval(callee, state);
            let site = self.site(node);
            self.indirect_calls.insert(site);
        }
        let values = arguments
            .iter()
            .map(|argument| self.eval(argument, state))
            .collect::<Vec<_>>();
        // The callee's clause: a declaration in the bounds environment (in
        // force or held), else this unit's inference.
        let mut obligations = Vec::new();
        if let Some(callee_name) = &name {
            if let Some(declared) = self.env.declared.get(callee_name) {
                self.consulted.insert(callee_name.clone());
                if declared.parameters == values.len() {
                    for (position, text) in &declared.positions {
                        obligations.push((*position, text.clone(), declared.held.clone()));
                    }
                } else {
                    self.reason(format!(
                        "null-declaration-withdrawn: `{callee_name}`'s declaration does not match the call's arguments"
                    ));
                }
            } else if let Some(summary) = self.env.summaries.get(callee_name)
                && callee_name != &self.function
            {
                if !summary.derefs.is_empty() {
                    self.consulted.extend(summary.dependencies.iter().cloned());
                }
                for position in &summary.derefs {
                    if *position < values.len() {
                        let formal = self
                            .env
                            .unit
                            .definitions
                            .get(callee_name)
                            .and_then(|definition| {
                                kids(definition)
                                    .filter(|c| kind(c) == "ParmVarDecl")
                                    .nth(*position)
                            })
                            .and_then(|p| p["name"].as_str())
                            .unwrap_or("?")
                            .to_owned();
                        obligations.push((
                            *position,
                            format!("inferred `{callee_name}` quant null-deref #{formal}"),
                            None,
                        ));
                    }
                }
                if !summary.derefs.is_empty() {
                    self.consulted.insert(format!("inferred:{callee_name}"));
                }
            } else if !self.env.unit.definitions.contains_key(callee_name)
                && let Some(travelled) = self.env.travelled.get(callee_name)
            {
                // Card NULL-TRAVEL-CALLER-REINFERENCE (rule 14v): a confirmed
                // cross-unit callee's exported inferred clauses enter the
                // caller's environment. Same-unit definitions never consult
                // travelled exports, and arity mismatch fails closed.
                if travelled.parameters == values.len() && !travelled.inferred.is_empty() {
                    self.consulted.extend(travelled.dependencies.iter().cloned());
                    self.consulted
                        .insert(format!("cross-unit-inferred:{callee_name}"));
                    for (position, formal) in &travelled.inferred {
                        if *position < values.len() {
                            let subject = match &travelled.home_file {
                                Some(home) => format!(
                                    "cross-unit inferred `{callee_name}` quant null-deref #{formal} ({home})"
                                ),
                                None => format!(
                                    "cross-unit inferred `{callee_name}` quant null-deref #{formal}"
                                ),
                            };
                            obligations.push((*position, subject, None));
                        }
                    }
                }
            }
        }
        for (position, text, held) in obligations {
            let (Some(argument), Some(value)) = (arguments.get(position), values.get(position))
            else {
                continue;
            };
            let mut probe = state.clone();
            let check_id = self.check(argument, "call-precondition", argument, value, &mut probe);
            if let Some(hold) = &held {
                // A held clause is not in force: it accuses nothing and moves
                // nothing (Pending at most).
                if self.recording
                    && let Some(record) = self.checks.get_mut(&check_id)
                    && !record.outcome.discharged()
                    && record.outcome != Outcome::Excluded
                {
                    record.outcome = Outcome::Held(hold.clone());
                }
            } else {
                *state = probe;
            }
            if self.recording
                && let Some(record) = self.checks.get_mut(&check_id)
            {
                record.subject = format!("{} at {text}", record.subject);
            }
        }
        // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): the callee's
        // `quant wellformed` obligations.
        if let Some(callee_name) = &name {
            self.cond_call(callee_name, arguments, &values, state);
        }
        // Card NULL-MEMBER-INVARIANT-SCOPE (rule 14z): a declared scope
        // entry is a caller obligation on the actual's member.
        if let Some(callee_name) = &name {
            if let Some(scope) = self.env.scopes.get(callee_name) {
                self.consulted.insert(callee_name.clone());
                if scope.parameters == values.len() {
                    for entry in scope.entries.clone() {
                        self.scope_obligation(
                            callee_name,
                            &scope.held.clone(),
                            &entry,
                            arguments,
                            &values,
                            state,
                        );
                    }
                } else {
                    self.reason(format!(
                        "null-declaration-withdrawn: `{callee_name}`'s scope declaration does not match the call's arguments"
                    ));
                }
            }
            // Card NULL-MEMBER-SCOPE-ENTRY-INFERENCE: in-unit inferred
            // stable-member scope entries are caller obligations too.
            if let Some(summary) = self.env.summaries.get(callee_name)
                && callee_name != &self.function
                && !summary.member_scopes.is_empty()
            {
                self.consulted.extend(summary.dependencies.iter().cloned());
                self.consulted.insert(format!("inferred:{callee_name}"));
                for entry in summary.member_scopes.clone() {
                    if entry.position < values.len() {
                        self.scope_obligation(
                            callee_name,
                            &None,
                            &entry,
                            arguments,
                            &values,
                            state,
                        );
                    }
                }
            }
        }
        // Card NULL-MEMBER-INVARIANT-SCOPE (rule 14x): a fill or copy of a
        // `struct TAG` object with a stable member is a whole-object store.
        if let Some(callee_name) = &name
            && scope::is_object_fill(callee_name)
            && let Some(destination) = arguments.first()
        {
            // Card FQ-64: every pointer type along the cast chain names the
            // object written (`memcpy((struct S *)p, ...)` writes a
            // `struct S`), so each one's members are attributed.
            let mut target = strip(destination);
            let mut pointees = Vec::new();
            loop {
                if let Some(pointee) = ty(target).trim().strip_suffix('*') {
                    pointees.push(pointee.trim().to_owned());
                }
                match kids(target).next() {
                    Some(inner)
                        if matches!(kind(target), "ImplicitCastExpr" | "CStyleCastExpr") =>
                    {
                        target = strip(inner);
                    }
                    _ => break,
                }
            }
            let whole = Nullness::maybe(Source::Other("a whole-object write".into()));
            let mut enclosed_tags = BTreeSet::new();
            let mut any_complete_record = false;
            let mut any_unreadable_record = false;
            for p in &pointees {
                if let Some(enclosed) = self.enclosed_records_of(p) {
                    if enclosed.unreadable {
                        any_unreadable_record = true;
                    } else {
                        any_complete_record = true;
                    }
                    enclosed_tags.extend(enclosed.tags);
                }
            }
            let stable = self.stable_fields_of_tags(&enclosed_tags);
            let declared = self.declared_fields_of_tags(&enclosed_tags);
            let attributed = !stable.is_empty() || !declared.is_empty();
            for member in stable {
                self.stable_store(node, member, WHOLE_OBJECT, &whole, state);
            }
            // Card FQ-64 & NULL-MEMBER-ENCLOSING-OBJECT-WRITES: and of each
            // declared member (rule 14t), including transitively enclosed
            // records.
            for member in declared {
                self.member_store(node, member, WHOLE_OBJECT, &whole, state);
            }
            // Card FQ-64 & NULL-MEMBER-ENCLOSING-OBJECT-WRITES: a fill or
            // copy that was not attributed, is not a member or element
            // sub-object, and either writes through an untyped pointer with
            // no complete record in its cast chain or names a record with an
            // unreadable layout, is sized.
            let spelled = ty(target).trim().to_owned();
            let untyped_dest = spelled
                .strip_suffix('*')
                .is_some_and(|p| scope::is_untyped_pointee(p, &self.env.unit.typedefs))
                && !any_complete_record;
            if self.recording
                && state.live
                && !attributed
                && (untyped_dest || any_unreadable_record)
                && !scope::is_sub_object(target)
                && self.sizes_untyped_writes()
            {
                let id = self.site(node);
                let record = UntypedWrite {
                    function: self.function.clone(),
                    line: self.line(node),
                    callee: callee_name.clone(),
                    destination: spelled,
                };
                self.untyped_writes.entry(id).or_insert(record);
            }
        }
        // Card NULL-CANDIDATE-TRIAGE (rule 14v): the pointer actuals of a
        // call to a function this unit neither defines nor declares, judged
        // as a check would be, for cross-unit travel.
        if self.recording
            && state.live
            && let Some(callee_name) = &name
            && !self.env.unit.definitions.contains_key(callee_name)
            && !self.env.declared.contains_key(callee_name)
            && !self
                .env
                .travelled
                .get(callee_name)
                .is_some_and(|t| t.parameters == values.len() && !t.inferred.is_empty())
        {
            for (position, (argument, value)) in arguments.iter().zip(&values).enumerate() {
                if !is_pointer(ty(argument)) {
                    continue;
                }
                let outcome = core::check(&value.null, false);
                let (sources, proofs) = match &outcome {
                    Outcome::Candidate(sources) => {
                        (sources.iter().map(Source::render).collect(), Vec::new())
                    }
                    Outcome::Proved(proofs) | Outcome::Moved(proofs) => {
                        (Vec::new(), proofs.iter().map(super::render_proof).collect())
                    }
                    _ => (Vec::new(), Vec::new()),
                };
                let site = self.site(node);
                let record = ExternalCall {
                    function: self.function.clone(),
                    callee: callee_name.clone(),
                    position,
                    arguments: arguments.len(),
                    line: self.line(argument),
                    subject: render(argument),
                    outcome: outcome.class(),
                    sources,
                    proofs,
                };
                self.external_calls
                    .entry((site, position))
                    .and_modify(|existing| {
                        if existing.outcome != record.outcome && record.outcome != "proved" {
                            *existing = record.clone();
                        }
                    })
                    .or_insert(record);
            }
        }
        // A call may write any memory a path names.
        self.memory_written(state, false);
        state.definite = false;
        let returns_pointer = is_pointer(ty(node));
        if let Some(callee_name) = &name
            && self.env.is_no_return(callee_name)
        {
            state.live = false;
        }
        if !returns_pointer {
            return Val::scalar();
        }
        let Some(callee_name) = name else {
            return Val::of(Nullness::maybe(Source::UncontractedResult(
                "indirect call".into(),
            )));
        };
        // `__builtin_alloca` returns the address of the space it allocated:
        // the builtin has no failure result (exhausting the stack is not a
        // null return).
        if matches!(
            callee_name.as_str(),
            "__builtin_alloca" | "__builtin_alloca_with_align"
        ) {
            return Val::of(Nullness::proved(Proof::NonNullResult(format!(
                "builtin:{callee_name}"
            ))));
        }
        // Card NULL-CANDIDATE-TRIAGE (rule 14u): a declared non-null result.
        // Card RUST-SIDE-CONTRACT-MIGRATION phase 3: the C library's `errno`
        // accessor (`__errno_location`, C11 7.5p2) is one, declared flexible
        // in quirin-provider-libc's `libc/null_deref.qv`; no name is read
        // non-null here without a declaration.
        if self
            .env
            .results
            .get(&callee_name)
            .is_some_and(|r| r.held.is_none())
        {
            self.consulted.insert(format!("result:{callee_name}"));
            return Val::of(Nullness::proved(Proof::NonNullResult(format!(
                "declared-result:{callee_name}"
            ))));
        }
        if let Some(summary) = self.env.summaries.get(&callee_name)
            && summary.returns_non_null
            && callee_name != self.function
        {
            self.consulted.extend(summary.dependencies.iter().cloned());
            return Val::of(Nullness::proved(Proof::NonNullResult(format!(
                "summary:{callee_name}"
            ))));
        }
        let contract = crate::contract_dependencies::unrecorded(|| {
            self.env
                .resource
                .contract(&callee_name)
                .filter(|_| !self.env.checked_results.contains(&callee_name))
                .cloned()
        });
        let null = if let Some(effect) = contract
            .as_ref()
            .and_then(|c| c.multi_parent_borrow.as_ref())
        {
            if effect.nullable {
                Nullness::maybe(Source::Lookup(callee_name.clone()))
            } else if !effect.parent_params.is_empty()
                && effect
                    .parent_params
                    .iter()
                    .all(|&p| values.get(p).is_some_and(|v| v.null.is_non_null()))
            {
                Nullness::proved(Proof::NonNullResult(format!("declared:{callee_name}")))
            } else {
                Nullness::maybe(Source::NullableResult(callee_name.clone()))
            }
        } else {
            match contract.map(|c| c.result) {
                Some(ResourceReturnMode::Owned { nullable: true })
                | Some(ResourceReturnMode::Reallocated { nullable: true, .. })
                | Some(ResourceReturnMode::ArenaOrOwned { nullable: true, .. }) => {
                    Nullness::maybe(Source::Allocation(callee_name.clone()))
                }
                Some(ResourceReturnMode::Owned { nullable: false })
                | Some(ResourceReturnMode::Reallocated {
                    nullable: false, ..
                })
                | Some(ResourceReturnMode::ArenaOrOwned {
                    nullable: false, ..
                }) => Nullness::proved(Proof::NonNullResult(format!("declared:{callee_name}"))),
                Some(ResourceReturnMode::Derived { nullable: true, .. }) => {
                    Nullness::maybe(Source::Lookup(callee_name.clone()))
                }
                Some(ResourceReturnMode::Derived {
                    nullable: false,
                    parameter,
                    ..
                }) => match values.get(parameter) {
                    Some(base) => core::offset(&base.null),
                    None => Nullness::maybe(Source::NullableResult(callee_name.clone())),
                },
                Some(ResourceReturnMode::None | ResourceReturnMode::Removed { .. }) | None => {
                    Nullness::maybe(Source::UncontractedResult(callee_name.clone()))
                }
            }
        };
        // Card OTEL-PROTO-NULL-CONDITIONAL-READING (rule 93): a well-formed
        // result is marked.
        self.cond_result(Some(&callee_name), Val::of(null))
    }

    /// A condition on both arms.
    fn condition(&mut self, node: &Value, state: State, proof: Proof) -> (State, State) {
        let node = strip(node);
        // Card NULL-COUNT-GUARD (rule 105): after the condition's own reading
        // (rule 93's included), a count comparison states its arms' count
        // facts, deferring to rule 93 on every marked pointer.
        let found = count_guard::comparison(node, &self.counts);
        let (mut on_true, mut on_false) = self.condition_arms(node, state, proof);
        if let Some(found) = found {
            let line = self.line(node);
            for (arm, fact) in [
                (&mut on_true, found.on_true),
                (&mut on_false, found.on_false),
            ] {
                if let Some(fact) = fact
                    && arm.live
                {
                    arm.counts.state(&mut arm.vars, &found.count, fact, line);
                }
            }
        }
        (on_true, on_false)
    }

    /// A condition on both arms, before rule 105's count facts.
    fn condition_arms(&mut self, node: &Value, state: State, proof: Proof) -> (State, State) {
        // A pointer in a boolean context (`!p`'s operand, a `p` Clang left
        // without a `PointerToBoolean` cast) is a NULL test.
        if is_pointer(ty(node)) {
            let mut state = state;
            let value = self.eval(node, &mut state);
            return self.refine(&value, state, proof);
        }
        match kind(node) {
            "UnaryOperator" if node["opcode"] == "!" => {
                let Some(operand) = kids(node).next() else {
                    return (state.clone(), state);
                };
                let (on_true, on_false) = self.condition(operand, state, proof);
                (on_false, on_true)
            }
            "BinaryOperator" => {
                let mut parts = kids(node);
                let (Some(lhs), Some(rhs)) = (parts.next(), parts.next()) else {
                    return (state.clone(), state);
                };
                match node["opcode"].as_str().unwrap_or("") {
                    "&&" => {
                        let decided = self
                            .short_circuit_peel
                            .then(|| {
                                short_circuit::decide_bool(
                                    lhs,
                                    &state.int_consts,
                                    &self.env.unit.enum_values,
                                )
                            })
                            .flatten();
                        let (t1, mut f1) = self.condition(lhs, state, proof.clone());
                        if decided == Some(true) {
                            f1 = State::dead(t1.firsts.len());
                        }
                        let (t2, f2) = self.condition(rhs, t1, proof);
                        (t2, f1.join(&f2))
                    }
                    "||" => {
                        let decided = self
                            .short_circuit_peel
                            .then(|| {
                                short_circuit::decide_bool(
                                    lhs,
                                    &state.int_consts,
                                    &self.env.unit.enum_values,
                                )
                            })
                            .flatten();
                        let (mut t1, f1) = self.condition(lhs, state, proof.clone());
                        if decided == Some(false) {
                            t1 = State::dead(f1.firsts.len());
                        }
                        let (t2, f2) = self.condition(rhs, f1, proof);
                        (t1.join(&t2), f2)
                    }
                    "," => {
                        let mut state = state;
                        self.eval(lhs, &mut state);
                        self.condition(rhs, state, proof)
                    }
                    op @ ("==" | "!=") => {
                        let mut state = state;
                        let left = self.eval(lhs, &mut state);
                        let right = self.eval(rhs, &mut state);
                        let tested = if right.null_constant && is_pointer(ty(strip(lhs))) {
                            Some(left)
                        } else if left.null_constant && is_pointer(ty(strip(rhs))) {
                            Some(right)
                        } else {
                            None
                        };
                        let Some(tested) = tested else {
                            let mut on_true = state.clone().not_definite();
                            let mut on_false = state.not_definite();
                            // Card OTEL-PROTO-NULL-CONDITIONAL-READING: a
                            // oneof case or a nonzero count.
                            self.cond_compare(op, lhs, rhs, &mut on_true, &mut on_false);
                            return (on_true, on_false);
                        };
                        let (non_null, null) = self.refine(&tested, state, proof);
                        if op == "!=" {
                            (non_null, null)
                        } else {
                            (null, non_null)
                        }
                    }
                    op => {
                        let mut state = state;
                        self.eval(node, &mut state);
                        let mut on_true = state.clone().not_definite();
                        let mut on_false = state.not_definite();
                        // Card OTEL-PROTO-NULL-CONDITIONAL-READING: an index
                        // below a count, a positive count.
                        self.cond_compare(op, lhs, rhs, &mut on_true, &mut on_false);
                        (on_true, on_false)
                    }
                }
            }
            "ImplicitCastExpr" if node["castKind"] == "PointerToBoolean" => {
                let mut state = state;
                let Some(operand) = kids(node).next() else {
                    return (state.clone(), state);
                };
                let value = self.eval(operand, &mut state);
                self.refine(&value, state, proof)
            }
            "ImplicitCastExpr" | "CStyleCastExpr"
                if matches!(
                    node["castKind"].as_str(),
                    Some("IntegralCast" | "IntegralToBoolean" | "NoOp")
                ) =>
            {
                let Some(operand) = kids(node).next() else {
                    return (state.clone(), state);
                };
                self.condition(operand, state, proof)
            }
            "CallExpr"
                if callee_name(node)
                    .as_deref()
                    .and_then(crate::value_identity_builtins::result_arg_index)
                    .is_some() =>
            {
                let arg_index = callee_name(node)
                    .as_deref()
                    .and_then(crate::value_identity_builtins::result_arg_index)
                    .unwrap();
                let parts = kids(node).collect::<Vec<_>>();
                let arguments = parts.get(1..).unwrap_or(&[]);
                let Some(target) = arguments.get(arg_index) else {
                    return (state.clone(), state);
                };
                let mut state = state;
                for before in arguments.iter().take(arg_index) {
                    self.eval(before, &mut state);
                }
                let (mut on_true, mut on_false) = self.condition(target, state, proof);
                for after in arguments.iter().skip(arg_index + 1) {
                    self.eval(after, &mut on_true);
                    self.eval(after, &mut on_false);
                }
                (on_true, on_false)
            }
            "IntegerLiteral" => {
                let zero = node["value"].as_str() == Some("0");
                let dead = State::dead(state.firsts.len());
                if zero { (dead, state) } else { (state, dead) }
            }
            // `*"text"`, the first character of a non-empty string literal,
            // is a nonzero constant (`rd_assert(!*"...")`, `RD_BUG`).
            _ if string_literal_first_char(node).is_some_and(|nonzero| nonzero) => {
                let dead = State::dead(state.firsts.len());
                (state, dead)
            }
            _ => {
                let mut state = state;
                self.eval(node, &mut state);
                let mut on_true = state.clone().not_definite();
                // Card OTEL-PROTO-NULL-CONDITIONAL-READING: an unsigned count
                // in a truth context is positive on the true arm.
                self.cond_truth(node, &mut on_true);
                (on_true, state.not_definite())
            }
        }
    }

    // -----------------------------------------------------------------------
    // Statements
    // -----------------------------------------------------------------------

    pub(super) fn stmt(&mut self, node: &Value, state: State) -> State {
        match kind(node) {
            "CompoundStmt" => {
                let mut state = state;
                for child in kids(node) {
                    state = self.stmt(child, state);
                }
                state
            }
            "DeclStmt" => {
                let mut state = state;
                for decl in kids(node) {
                    if kind(decl) != "VarDecl" {
                        continue;
                    }
                    let id = decl["id"].as_str().unwrap_or("").to_owned();
                    state.counts.forget(&id);
                    state.int_consts.forget(&id);
                    // Card OTEL-PROTO-NULL-CONDITIONAL-READING: a declaration
                    // is a fresh variable: no fact names it.
                    if self.cond.enabled {
                        state.facts.write_variable(&format!("s:{id}"));
                        state.facts.write_variable(&format!("t:{id}"));
                    }
                    let init = kids(decl).find(|c| !kind(c).ends_with("Attr") && present(c));
                    let static_storage =
                        matches!(decl["storageClass"].as_str(), Some("static" | "extern"));
                    // Card FQ-79: a declaration is a fresh variable: no copy
                    // link names it.
                    Self::unlink_variable(&mut state, &id);
                    match init {
                        Some(init) if !static_storage => {
                            let value = self.eval(init, &mut state);
                            if let Some(decl_ty) = self.int_locals.get(&id)
                                && let Some(const_val) = short_circuit::const_int(
                                    init,
                                    &state.int_consts,
                                    &self.env.unit.enum_values,
                                )
                                && short_circuit::fits_type(const_val, decl_ty)
                            {
                                state.int_consts.set(id.clone(), const_val);
                            }
                            if self.tracked.contains(&id) {
                                if is_pointer(ty(decl)) {
                                    Self::link_copy(&mut state, &id, &value);
                                }
                                let ident = value.ident.or_else(|| Some(self.site(decl)));
                                state.vars.insert(
                                    id.clone(),
                                    Val {
                                        place: Some(Place::Var(id.clone())),
                                        null_constant: false,
                                        ident,
                                        ..value
                                    },
                                );
                            } else if is_pointer(ty(decl)) {
                                state.paths.insert(
                                    format!("g:{id}"),
                                    PathFact {
                                        null: value.null,
                                        effective_type: false,
                                    },
                                );
                            }
                        }
                        Some(_) => {}
                        None if self.tracked.contains(&id) => {
                            let name = decl["name"].as_str().unwrap_or("?").to_owned();
                            state.vars.insert(
                                id.clone(),
                                Val {
                                    place: Some(Place::Var(id.clone())),
                                    ..Val::of(Nullness::maybe(Source::Uninitialized(name)))
                                },
                            );
                        }
                        None => {}
                    }
                }
                state
            }
            "NullStmt" => state,
            "IfStmt" => self.if_stmt(node, state),
            "WhileStmt" => {
                let parts = kids(node).filter(|c| present(c)).collect::<Vec<_>>();
                let (Some(cond), Some(body)) = (parts.first(), parts.last()) else {
                    self.reason("null-unsupported-form: WhileStmt".into());
                    return state;
                };
                self.loop_stmt(Some(cond), body, None, false, state)
            }
            "DoStmt" => {
                let parts = kids(node).collect::<Vec<_>>();
                let (Some(body), Some(cond)) = (parts.first(), parts.get(1)) else {
                    self.reason("null-unsupported-form: DoStmt".into());
                    return state;
                };
                self.loop_stmt(Some(cond), body, None, true, state)
            }
            "ForStmt" => {
                let parts = kids(node).collect::<Vec<_>>();
                if parts.len() != 5 {
                    self.reason("null-unsupported-form: ForStmt".into());
                    return state;
                }
                let mut state = state;
                if present(parts[0]) {
                    state = self.stmt(parts[0], state);
                }
                let cond = present(parts[2]).then_some(parts[2]);
                let inc = present(parts[3]).then_some(parts[3]);
                self.loop_stmt(cond, parts[4], inc, false, state)
            }
            "SwitchStmt" => self.switch_stmt(node, state),
            "CaseStmt" | "DefaultStmt" => {
                let entry = self.switches.last().cloned();
                let mut state = match entry {
                    Some((mut entry, depth)) if depth == self.loops.len() => {
                        // Card OTEL-PROTO-NULL-CONDITIONAL-READING: the
                        // label's discriminant fact.
                        self.cond_case_label(node, &mut entry);
                        state.join(&entry)
                    }
                    _ => {
                        // A label inside a loop nested in its switch, or no
                        // switch: the jump into it is not read.
                        self.reason(
                            "null-unsupported-form: a case label the walk cannot enter".into(),
                        );
                        self.widen_all(state, "case")
                    }
                };
                state.definite = false;
                let sub = kids(node).rfind(|c| present(c));
                let is_case = kind(node) == "CaseStmt";
                match sub {
                    Some(sub) if !is_case || kids(node).filter(|c| present(c)).count() > 1 => {
                        self.stmt(sub, state)
                    }
                    _ => state,
                }
            }
            "BreakStmt" => {
                if let Some(frame) = self.loops.last_mut() {
                    frame.breaks = frame.breaks.join(&state);
                } else {
                    self.reason("null-unsupported-form: a break outside a loop or switch".into());
                }
                State::dead(state.firsts.len())
            }
            "ContinueStmt" => {
                if let Some(frame) = self.loops.iter_mut().rev().find(|f| !f.switch) {
                    frame.continues = frame.continues.join(&state);
                } else {
                    self.reason("null-unsupported-form: a continue outside a loop".into());
                }
                State::dead(state.firsts.len())
            }
            "ReturnStmt" => {
                let mut state = state;
                if let Some(value) = kids(node).next() {
                    let returned = self.eval(value, &mut state);
                    if state.live && is_pointer(ty(value)) {
                        self.stable_relies(&returned.null);
                        self.returns = Some(match &self.returns {
                            Some(previous) => previous.join(&returned.null),
                            None => returned.null,
                        });
                    }
                }
                if state.live {
                    self.exit(&state);
                }
                State::dead(state.firsts.len())
            }
            "LabelStmt" => {
                let label = node["declId"].as_str().unwrap_or("").to_owned();
                let mut state = state;
                if self.backward.contains(&label) {
                    let name = node["name"].as_str().unwrap_or("?").to_owned();
                    state = self.widen_all(state, &name);
                } else if let Some(arriving) = self.gotos.get(&label) {
                    state = state.join(arriving);
                }
                state.definite = false;
                match kids(node).next() {
                    Some(sub) => self.stmt(sub, state),
                    None => state,
                }
            }
            "GotoStmt" => {
                let label = node["targetLabelDeclId"].as_str().unwrap_or("").to_owned();
                if !self.backward.contains(&label) {
                    let joined = match self.gotos.get(&label) {
                        Some(previous) => previous.join(&state),
                        None => state.clone(),
                    };
                    self.gotos.insert(label, joined);
                }
                State::dead(state.firsts.len())
            }
            "IndirectGotoStmt" => {
                self.reason("null-unsupported-form: IndirectGotoStmt".into());
                State::dead(state.firsts.len())
            }
            "AttributedStmt" => {
                let mut state = state;
                for child in kids(node).filter(|c| !kind(c).ends_with("Attr")) {
                    state = self.stmt(child, state);
                }
                state
            }
            "GCCAsmStmt" | "MSAsmStmt" => {
                let mut state = state;
                for child in kids(node) {
                    self.eval(child, &mut state);
                }
                let label = "asm".to_owned();
                self.widen_all(state, &label)
            }
            _ => {
                let mut state = state;
                self.eval(node, &mut state);
                state
            }
        }
    }

    /// Every fact forgotten (a label a later `goto` reaches, an asm).
    fn widen_all(&self, mut state: State, why: &str) -> State {
        for value in state.vars.values_mut() {
            *value = Val {
                place: value.place.clone(),
                ..Val::of(Nullness::maybe(Source::Other(format!("label:{why}"))))
            };
        }
        state.paths.clear();
        state.copies.clear();
        state.counts.clear();
        state.facts.clear();
        state.int_consts.clear();
        for firsts in &mut state.firsts {
            firsts.insert(First::Other);
        }
        for firsts in state.member_firsts.values_mut() {
            firsts.insert(First::Other);
        }
        state.definite = false;
        state
    }

    fn if_stmt(&mut self, node: &Value, state: State) -> State {
        let parts = kids(node).filter(|c| present(c)).collect::<Vec<_>>();
        let (Some(cond), Some(then)) = (parts.first(), parts.get(1)) else {
            self.reason("null-unsupported-form: IfStmt".into());
            return state;
        };
        let otherwise = parts.get(2);
        // `assert(B)` expands to `if (B) ; else __assert_fail(...);`: its
        // surviving arm is an assertion (a listed premise), not a test.
        let asserted = kind(then) == "NullStmt"
            && otherwise.is_some_and(|e| {
                kind(e) == "CallExpr" && callee_name(e).is_some_and(|n| ast::is_assert_failure(&n))
            });
        let line = self.line(cond);
        let proof = if asserted {
            Proof::Asserted(line)
        } else {
            Proof::Tested(line)
        };
        let (on_true, on_false) = self.condition(cond, state, proof);
        let after_then = self.stmt(then, on_true);
        let after_else = match otherwise {
            Some(otherwise) => self.stmt(otherwise, on_false),
            None => on_false,
        };
        after_then.join(&after_else)
    }

    fn switch_stmt(&mut self, node: &Value, state: State) -> State {
        let parts = kids(node).filter(|c| present(c)).collect::<Vec<_>>();
        let (Some(cond), Some(body)) = (parts.first(), parts.last()) else {
            self.reason("null-unsupported-form: SwitchStmt".into());
            return state;
        };
        let mut state = state;
        self.eval(cond, &mut state);
        state.definite = false;
        self.cond_switch_enter(cond, &state);
        let has_default = contains_default(body);
        let formals = state.firsts.len();
        self.loops.push(LoopFrame {
            breaks: State::dead(formals),
            continues: State::dead(formals),
            switch: true,
        });
        self.switches.push((state.clone(), self.loops.len()));
        // The body is entered only through its labels.
        let end = self.stmt(body, State::dead(formals));
        self.switches.pop();
        self.cond_switch_leave();
        let frame = self.loops.pop().expect("the switch frame");
        let mut out = end.join(&frame.breaks);
        if !has_default {
            out = out.join(&state);
        }
        out
    }

    fn loop_stmt(
        &mut self,
        cond: Option<&Value>,
        body: &Value,
        inc: Option<&Value>,
        body_first: bool,
        entry: State,
    ) -> State {
        let entry = entry.not_definite();
        let formals = entry.firsts.len();
        let recording = self.recording;
        // Card OTEL-NULL-SHORT-CIRCUIT-FORMAL: peel the first iteration when
        // a pre-test loop's condition has a constant-decided short-circuit
        // continuation prefix (`true && rhs` or `false || rhs`).
        if !body_first
            && entry.live
            && cond.is_some_and(|c| {
                short_circuit::has_continuation_prefix(
                    c,
                    &entry.int_consts,
                    &self.env.unit.enum_values,
                )
            })
        {
            let (first_exit, first_back) =
                self.loop_once(cond, body, inc, false, entry, formals, true);
            if !first_back.live {
                return first_exit;
            }
            self.recording = false;
            let mut head = first_back.clone();
            let mut converged = false;
            for _ in 0..LOOP_ITERATIONS {
                let (_, back) =
                    self.loop_once(cond, body, inc, false, head.clone(), formals, false);
                let next = first_back.join(&back);
                if next == head {
                    converged = true;
                    break;
                }
                head = next;
            }
            self.recording = recording;
            if !converged {
                self.reason(
                    "null-loop-unconverged: a loop's facts did not reach a fixed point".into(),
                );
            }
            let (rest_exit, _) = self.loop_once(cond, body, inc, false, head, formals, false);
            return first_exit.join(&rest_exit);
        }
        self.recording = false;
        let mut head = entry.clone();
        let mut converged = false;
        for _ in 0..LOOP_ITERATIONS {
            let (_, back) =
                self.loop_once(cond, body, inc, body_first, head.clone(), formals, false);
            let next = entry.join(&back);
            if next == head {
                converged = true;
                break;
            }
            head = next;
        }
        self.recording = recording;
        if !converged {
            self.reason("null-loop-unconverged: a loop's facts did not reach a fixed point".into());
        }
        let (exit, _) = self.loop_once(cond, body, inc, body_first, head, formals, false);
        exit
    }

    /// One pass of a loop from `head`: the exit state and the back edge.
    #[allow(clippy::too_many_arguments)]
    fn loop_once(
        &mut self,
        cond: Option<&Value>,
        body: &Value,
        inc: Option<&Value>,
        body_first: bool,
        head: State,
        formals: usize,
        peel_cond: bool,
    ) -> (State, State) {
        self.loops.push(LoopFrame {
            breaks: State::dead(formals),
            continues: State::dead(formals),
            switch: false,
        });
        let (exit_test, back) = if body_first {
            let after_body = self.stmt(body, head);
            let frame_continues = self
                .loops
                .last()
                .map(|f| f.continues.clone())
                .expect("frame");
            let before_test = after_body.join(&frame_continues);
            match cond {
                Some(cond) => {
                    let line = self.line(cond);
                    let (on_true, on_false) =
                        self.condition(cond, before_test, Proof::Tested(line));
                    (on_false, on_true)
                }
                None => (State::dead(formals), before_test),
            }
        } else {
            let (on_true, on_false) = match cond {
                Some(cond) => {
                    let line = self.line(cond);
                    let prev_peel = self.short_circuit_peel;
                    self.short_circuit_peel = peel_cond;
                    let arms = self.condition(cond, head, Proof::Tested(line));
                    self.short_circuit_peel = prev_peel;
                    arms
                }
                None => (head, State::dead(formals)),
            };
            let after_body = self.stmt(body, on_true);
            let frame_continues = self
                .loops
                .last()
                .map(|f| f.continues.clone())
                .expect("frame");
            let mut back = after_body.join(&frame_continues);
            if let Some(inc) = inc {
                self.eval(inc, &mut back);
            }
            (on_false, back)
        };
        let frame = self.loops.pop().expect("the loop frame");
        (exit_test.join(&frame.breaks), back)
    }
}

/// Whether `node` reads the first character of a string literal (`*"x"`,
/// through value-preserving casts), and whether that character is nonzero.
fn string_literal_first_char(node: &Value) -> Option<bool> {
    let mut node = strip(node);
    while kind(node) == "ImplicitCastExpr"
        && matches!(
            node["castKind"].as_str(),
            Some("LValueToRValue" | "IntegralCast" | "NoOp")
        )
    {
        node = strip(kids(node).next()?);
    }
    if kind(node) != "UnaryOperator" || node["opcode"] != "*" {
        return None;
    }
    let mut operand = strip(kids(node).next()?);
    while kind(operand) == "ImplicitCastExpr"
        && matches!(
            operand["castKind"].as_str(),
            Some("ArrayToPointerDecay" | "NoOp")
        )
    {
        operand = strip(kids(operand).next()?);
    }
    if kind(operand) != "StringLiteral" {
        return None;
    }
    let text = operand["value"].as_str()?;
    // The JSON spelling is the source literal, quotes included.
    let first = text.strip_prefix('"')?.chars().next()?;
    Some(first != '"' && !text.starts_with("\"\\0"))
}

/// The expression of a generic selection's selected association.
fn selected_association(node: &Value) -> Option<&Value> {
    kids(node)
        .find(|c| c["selected"] == true)
        .and_then(|association| kids(association).next_back())
}

fn contains_default(node: &Value) -> bool {
    match kind(node) {
        "DefaultStmt" => true,
        "SwitchStmt" => false,
        _ => kids(node).any(contains_default),
    }
}

const STATEMENT_KINDS: [&str; 19] = [
    "CompoundStmt",
    "DeclStmt",
    "NullStmt",
    "IfStmt",
    "WhileStmt",
    "DoStmt",
    "ForStmt",
    "SwitchStmt",
    "CaseStmt",
    "DefaultStmt",
    "BreakStmt",
    "ContinueStmt",
    "ReturnStmt",
    "LabelStmt",
    "GotoStmt",
    "IndirectGotoStmt",
    "AttributedStmt",
    "GCCAsmStmt",
    "MSAsmStmt",
];

pub(super) fn is_expression_kind(node: &Value) -> bool {
    is_expression(node)
}

fn is_expression(node: &Value) -> bool {
    !STATEMENT_KINDS.contains(&kind(node))
}

/// The worse of two outcomes recorded for one check (a check reached twice).
fn worse(a: &Outcome, b: &Outcome) -> Outcome {
    let rank = |o: &Outcome| match o {
        Outcome::Excluded => 0,
        Outcome::Proved(_) => 1,
        Outcome::Moved(_) => 2,
        Outcome::Held(_) => 3,
        Outcome::Candidate(_) => 4,
        Outcome::Violation { reachable: false } => 5,
        Outcome::Violation { reachable: true } => 6,
    };
    match (a, b) {
        (Outcome::Candidate(x), Outcome::Candidate(y)) => {
            Outcome::Candidate(x.union(y).cloned().collect())
        }
        _ if rank(a) >= rank(b) => a.clone(),
        _ => b.clone(),
    }
}
