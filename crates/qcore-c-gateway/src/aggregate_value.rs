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

//! Card **CG14-AGGREGATE-VALUES-AND-INITIALIZERS** (gateway rule 11f):
//! whole-record copies, braced initializers, compound literals and string
//! initializers of character arrays, read from the Clang AST on route G.
//!
//! ## What was refused
//!
//! The lexical gate refuses every statement holding a brace (`braced
//! initializer, expression, or declaration is not modeled`), W46's typed
//! statement reader stores and reads only scalars and pointers (its `path`
//! requires a scalar place), and a character array initialised from a string
//! literal is an unrecognised destination. So `*a = *b`, `h->value =
//! h->value`, `struct P s = { 0 };`, `q_observe(&(struct P){ .x = 1 })` and
//! `char buf[] = "abc";` kept their refusals (CG00's M08–M11 controls).
//!
//! ## The four forms
//!
//! 1. **Copies (M08).** `P = Q` and `T l = Q;` of record type are a field-wise
//!    copy. A copied scalar is a scalar read and write; a copied pointer member
//!    would be an *alias* of the source's value, never a second owner
//!    (`QCore.AggregateValue.copy_adds_no_owner`). This rule admits a copy only
//!    of a **custody-free** record ([`AggregateFacts::class_of`]: every member,
//!    transitively, a builtin scalar, an enumeration, or an array or record of
//!    them), whose copy moves no identity at all: it is the source place's
//!    typed read and the destination place's typed store, each with the
//!    place's own per-hop obligations (W46/CG10's [`Reader::path`], asked with
//!    [`Reader::aggregate_target`]). A record with a pointer member is
//!    refused by name (`pointer-members`): the owned-field model forbids
//!    copying a record that holds an owned field
//!    (`QCore.AggregateOwnedField.an_aggregate_is_never_copied`), and no
//!    contract or owner premise here says which copy owns, or that the source's
//!    members own nothing. A union copy composes with CG13's reading: its path
//!    steps are decided by rule 10w as a scalar read or store, and a union
//!    that can hold a pointer is not custody-free.
//! 2. **Initializers (M09).** A declaration of an automatic record or array
//!    initialised by a braced list is read from Clang's *semantic*
//!    `InitListExpr`, where every member and element is explicit: a designator
//!    is resolved to its member, and a member or element the list does not name
//!    is an `ImplicitValueInitExpr` (or the array filler), the zero of its type.
//!    A zero pointer member is the null pointer, with no identity
//!    (`QCore.AggregateValue.zero_fill_has_no_identity`). Every leaf must carry
//!    no identity ([`Leaf::admitted`]): a zero, a scalar the typed reader reads
//!    (its places with their obligations), the null constant, a string literal,
//!    a function designator, or a custody-free record read as in (1). An
//!    initial alias — a formal's or local's pointer, a pointer read, an address,
//!    a call — refuses by name: the local would hold an identity no binding
//!    names. A local whose record or array can hold a pointer is guarded in
//!    the flow by rule 10v's pointer-store arm (owner `None`, value class
//!    `null`): it keeps its older refusal where a place rooted at the local is
//!    bound with a target or unknown (a stale binding its new value would
//!    contradict), and every such place is forgotten after it; as for every
//!    admitted pointer store, its body publishes no derived summary.
//! 3. **Compound literals (M10).** A compound literal in a function body has
//!    automatic storage whose lifetime is its enclosing block. Its value or
//!    address is admitted only as a whole actual of a contracted call at a
//!    `Borrowed` formal, with an initializer as in (2) that reads no memory: a
//!    borrow ends when the call returns, inside the block
//!    (`QCore.AggregateValue.a_literal_borrow_ends_in_its_block`). The actual
//!    carries no identity, so the call is instantiated (rule 10u) with the
//!    literal respelled as the null constant. A custody-taking formal refuses
//!    (`literal-custody-position`), and every other position — a `return`, a
//!    store, an initializer of a pointer — keeps the gate's refusal: an escape
//!    past its block is never admitted.
//! 4. **String initializers (M11).** `char buf[N] = "…";` (or `char buf[] =
//!    "…";`) of an automatic character array is a declaration with no custody
//!    effect. Its byte extent (`N`, or the literal's length with its
//!    terminator) and terminator fact (whether the literal's bytes plus the
//!    terminator fit) are recorded on the parity stream for CG16. **No bound
//!    is claimed** here: an access is read exactly as before, with no extent.
//!
//! Every other form refuses by name ([`Refusal`]), and a declined statement
//! keeps its older refusal byte for byte. The rule is asked after every
//! older route of the statement (hard invariant 3). Route T is unchanged: its
//! one initializer is the two-field `struct timeval`, and no T consumer
//! decides a wider one.
//!
//! The Lean model is `QCore.AggregateValue`; its decision vectors are this
//! module's [`COPY_VECTORS`], [`LEAF_VECTORS`] and [`LITERAL_VECTORS`].

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::typed_access_path::{Reader, qual};
use crate::typed_c_ast::{children, kind};

/// Recursion bound on type resolution: records cannot contain themselves by
/// value, so a chain this deep is refused as unread.
const DEPTH: usize = 32;

/// Split off the `(unnamed ...)` or `(anonymous ...)` location tag from a
/// Clang record type spelling, returning `(tag, remainder_after_tag)`.
fn split_unnamed_tag(text: &str) -> Option<(&str, &str)> {
    let start = text.find("(unnamed").or_else(|| text.find("(anonymous"))?;
    let tail = &text[start..];
    let close = tail.find(')')?;
    Some((&tail[..=close], &tail[close + 1..]))
}

/// Extract `(tag_kind, place)` from a single unnamed record spelling such as
/// `struct (unnamed struct at FILE:LINE:COL)` or
/// `struct holder::(unnamed at FILE:LINE:COL)`.
fn unnamed_record_place(text: &str) -> Option<(&str, &str)> {
    let (tag, rest) = split_unnamed_tag(text)?;
    let prefix = &text[..text.len() - tag.len() - rest.len()];
    if prefix.contains(['*', '(']) || rest.contains(['*', '(']) {
        return None;
    }
    let tag_kind = prefix
        .split_whitespace()
        .find(|word| !matches!(*word, "const" | "volatile" | "restrict" | "_Atomic"))
        .filter(|word| matches!(*word, "struct" | "union"))?;
    let place = tag
        .strip_suffix(')')
        .and_then(|inner| inner.split_once(" at "))
        .map(|(_, place)| place)
        .filter(|place| !place.is_empty())?;
    Some((tag_kind, place))
}

/// Extract all distinct `(tag_kind, place)` pairs from a Clang type spelling
/// (such as a `FieldDecl`, `VarDecl`, or `FunctionDecl` type).
fn unnamed_tags_in_text(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut offset = 0;
    while let Some((tag, rest)) = split_unnamed_tag(&text[offset..]) {
        let tag_start = text.len() - tag.len() - rest.len();
        let before = &text[..tag_start];
        let tag_kind = tag
            .strip_prefix("(unnamed ")
            .or_else(|| tag.strip_prefix("(anonymous "))
            .and_then(|s| s.split_whitespace().next())
            .filter(|k| matches!(*k, "struct" | "union"))
            .or_else(|| {
                before
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .rfind(|w| matches!(*w, "struct" | "union"))
            });
        let place = tag
            .strip_suffix(')')
            .and_then(|inner| inner.split_once(" at "))
            .map(|(_, place)| place)
            .filter(|place| !place.is_empty());
        if let (Some(kind), Some(place)) = (tag_kind, place) {
            let pair = (kind.to_owned(), place.to_owned());
            if !out.contains(&pair) {
                out.push(pair);
            }
        }
        offset = tag_start + tag.len();
    }
    out
}

// ---------------------------------------------------------------------------
// Record facts
// ---------------------------------------------------------------------------

/// The unit's record and typedef declarations, read from its Clang AST once.
#[derive(Clone, Debug, Default)]
pub(crate) struct AggregateFacts {
    /// A complete `RecordDecl` id → its members, in declaration order.
    records: BTreeMap<String, Vec<Member>>,
    /// `struct NAME` / `union NAME` → its one complete definition (`None`
    /// when the unit defines the spelling more than once).
    named: BTreeMap<String, Option<String>>,
    /// A `TypedefDecl` id → what it names.
    typedefs: BTreeMap<String, Target>,
    /// A typedef's name → its one declaration (`None` when ambiguous).
    typedef_names: BTreeMap<String, Option<String>>,
    /// Card CG10-READER-GAPS (rule 71b): a typedef's name → whether every
    /// declaration of it is directly a function type.
    function_typedefs: BTreeMap<String, bool>,
    /// Card DECLARED-MEMBER-FILLED-BY-CALLEE: a typedef name declared more
    /// than once → every declaration's id.
    repeated_typedefs: BTreeMap<String, Vec<String>>,
    /// Card UNREAD-MEMBER-SPELLINGS: a named `RecordDecl` id → its tag.
    tags: BTreeMap<String, String>,
    /// Card DECLARED-MEMBER-FILLED-BY-CALLEE: the functions C declares to
    /// return new untyped memory ([`allocator`]).
    allocators: BTreeSet<String>,
    /// Card DECLARED-MEMBER-WRITTEN-THROUGH-ANOTHER-TYPE: a union's
    /// `FieldDecl` id → the union's id.
    unions: BTreeMap<String, String>,
    /// Card NEW-RECORD-CELL-GUARD-NOT-CHECKED (rule 38c): a declared
    /// function's return type text (before `(`), when every declaration of
    /// that name agrees (`None` on disagreement).
    function_return_types: BTreeMap<String, Option<String>>,
    /// Card DECLARED-MEMBER-STORE-UNNAMED-RECORD: a `FieldDecl` id whose
    /// member type is an inline unnamed record (by value or array of values,
    /// not a pointer) → that complete `RecordDecl`'s id.
    field_inline: BTreeMap<String, String>,
    /// Card DECLARED-MEMBER-UNREAD-POINTEE: `(tag_kind, place)` from Clang's
    /// `(unnamed ... at FILE:LINE:COL)` / `(anonymous ... at FILE:LINE:COL)`
    /// spelling → its unique complete `RecordDecl` id (`None` on ambiguity).
    unnamed_by_place: BTreeMap<(String, String), Option<String>>,
    /// Card DECLARED-MEMBER-UNREAD-POINTEE: a declared function's parameter
    /// type texts by position, used to identify incomplete records that a
    /// counted-user contract names at a parameter.
    function_param_types: BTreeMap<String, Vec<BTreeSet<String>>>,
}

#[derive(Clone, Debug)]
struct Member {
    /// The `FieldDecl`'s id.
    id: String,
    /// Empty for an unnamed member.
    name: String,
    ty: Value,
    /// The record defined inline right before the member, when the member's
    /// type is that unnamed record.
    inline: Option<String>,
}

#[derive(Clone, Debug)]
enum Target {
    Record { id: String, tag: Option<String> },
    Enum,
    Alias(String),
    Type(Value),
}

/// The custody class of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeClass {
    /// A builtin scalar or an enumeration (or an array of them).
    Scalar,
    /// An object or function pointer (or an array of them).
    Pointer,
    /// A record none of whose members can hold a pointer.
    CustodyFree,
    /// A record some member of which (transitively) is a pointer.
    PointerBearing,
    /// A type this reader does not resolve (incomplete, ambiguous,
    /// `volatile`/`_Atomic`, or unlisted).
    Unread,
}

impl TypeClass {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::Pointer => "pointer",
            Self::CustodyFree => "custody-free",
            Self::PointerBearing => "pointer-bearing",
            Self::Unread => "unread",
        }
    }

    /// The class of a record or array from its members' (or element's)
    /// classes: unread dominates, then any pointer.
    fn join(classes: impl IntoIterator<Item = TypeClass>) -> TypeClass {
        let mut out = TypeClass::CustodyFree;
        for class in classes {
            match class {
                TypeClass::Unread => return TypeClass::Unread,
                TypeClass::Pointer | TypeClass::PointerBearing => out = TypeClass::PointerBearing,
                TypeClass::Scalar | TypeClass::CustodyFree => {}
            }
        }
        out
    }

    /// Whether a value of this class can hold an identity.
    pub(crate) fn may_hold_identity(self) -> bool {
        !matches!(self, Self::Scalar | Self::CustodyFree)
    }
}

/// The name of a function whose declaration says that no other pointer reaches
/// what it returns: a `void *` with the attribute `malloc`, or with
/// `alloc_size` and no pointer parameter. `realloc` has the second attribute
/// and may return the object it was handed.
fn allocator(function: &Value) -> Option<String> {
    let parts = children(function);
    let has = |attribute: &str| parts.iter().any(|part| kind(part) == attribute);
    let handed_a_pointer = || {
        parts.iter().any(|part| {
            kind(part) == "ParmVarDecl"
                && part["type"]["desugaredQualType"]
                    .as_str()
                    .or_else(|| part["type"]["qualType"].as_str())
                    .is_none_or(|ty| ty.contains(['*', '[']))
        })
    };
    let returns_memory = function["type"]["qualType"]
        .as_str()
        .is_some_and(|ty| ty.starts_with("void *("));
    (returns_memory && (has("RestrictAttr") || has("AllocSizeAttr") && !handed_a_pointer()))
        .then(|| function["name"].as_str().map(str::to_owned))
        .flatten()
}

impl AggregateFacts {
    /// Collect the facts of every record and typedef under `node`.
    pub(crate) fn collect(node: &Value, facts: &mut Self) {
        match kind(node) {
            "RecordDecl" if node["completeDefinition"].as_bool() == Some(true) => {
                facts.record(node);
            }
            "TypedefDecl" => facts.typedef(node),
            "FunctionDecl" => {
                facts.allocators.extend(allocator(node));
                facts.record_function_return(node);
                facts.record_function_params(node);
            }
            _ => {}
        }
        let track_siblings = kind(node) != "RecordDecl";
        let mut pending_unnamed: Vec<(&str, &str)> = Vec::new();
        for child in children(node) {
            if track_siblings {
                match kind(child) {
                    "RecordDecl" => {
                        if child["completeDefinition"].as_bool() == Some(true)
                            && child["name"].as_str().is_none_or(str::is_empty)
                            && let (Some(id), Some(tag_kind @ ("struct" | "union"))) =
                                (child["id"].as_str(), child["tagUsed"].as_str())
                        {
                            pending_unnamed.push((id, tag_kind));
                        } else {
                            pending_unnamed.clear();
                        }
                    }
                    "VarDecl" | "FunctionDecl" | "TypedefDecl" if !pending_unnamed.is_empty() => {
                        let text = child["type"]["qualType"].as_str().unwrap_or("");
                        let places = unnamed_tags_in_text(text);
                        if pending_unnamed.len() == places.len()
                            && pending_unnamed
                                .iter()
                                .zip(&places)
                                .all(|((_, k), (pk, _))| *k == pk.as_str())
                        {
                            for ((id, _), (pk, place)) in pending_unnamed.iter().zip(&places) {
                                facts.record_unnamed_place(pk, place, id);
                            }
                        }
                        pending_unnamed.clear();
                    }
                    _ => pending_unnamed.clear(),
                }
            }
            Self::collect(child, facts);
        }
    }

    fn record_unnamed_place(&mut self, tag_kind: &str, place: &str, id: &str) {
        let key = (tag_kind.to_owned(), place.to_owned());
        match self.unnamed_by_place.get(&key) {
            None => {
                self.unnamed_by_place.insert(key, Some(id.to_owned()));
            }
            Some(Some(existing)) if existing == id => {}
            Some(_) => {
                self.unnamed_by_place.insert(key, None);
            }
        }
    }

    fn record(&mut self, record: &Value) {
        let Some(id) = record["id"].as_str() else {
            return;
        };
        let mut members = Vec::new();
        // The immediately preceding complete inline `RecordDecl` id, paired
        // with the `(unnamed ...)` / `(anonymous ...)` location tag of the
        // first `FieldDecl` that referenced it, so `struct { int x; } a, b;`
        // binds every declarator in the group without bleeding into an
        // unrelated later field.
        let mut previous: Option<(&str, Option<&str>)> = None;
        for child in children(record) {
            match kind(child) {
                "RecordDecl" => {
                    previous = (child["completeDefinition"].as_bool() == Some(true))
                        .then(|| child["id"].as_str())
                        .flatten()
                        .map(|rec_id| (rec_id, None));
                }
                "FieldDecl" => {
                    let text = child["type"]["qualType"].as_str().unwrap_or("");
                    let inline = if let (Some((rec_id, pinned_tag)), Some((tag, rest))) =
                        (&mut previous, split_unnamed_tag(text))
                    {
                        let matches_tag = match pinned_tag {
                            Some(expected) => *expected == tag,
                            None => {
                                *pinned_tag = Some(tag);
                                true
                            }
                        };
                        let prefix = &text[..text.len() - tag.len() - rest.len()];
                        let is_pointer = prefix.contains(['*', '(']) || rest.contains(['*', '(']);
                        if matches_tag {
                            if let Some((tag_kind, place)) =
                                unnamed_tags_in_text(text).into_iter().next()
                            {
                                self.record_unnamed_place(&tag_kind, &place, rec_id);
                            }
                            (!is_pointer).then(|| (*rec_id).to_owned())
                        } else {
                            previous = None;
                            None
                        }
                    } else {
                        previous = None;
                        None
                    };
                    let field = child["id"].as_str().unwrap_or_default();
                    if record["tagUsed"].as_str() == Some("union") {
                        self.unions.insert(field.to_owned(), id.to_owned());
                    }
                    if let Some(ref inline_id) = inline
                        && !field.is_empty()
                    {
                        self.field_inline
                            .insert(field.to_owned(), inline_id.clone());
                    }
                    members.push(Member {
                        id: field.to_owned(),
                        name: child["name"].as_str().unwrap_or_default().to_owned(),
                        ty: child["type"].clone(),
                        inline,
                    });
                }
                _ => previous = None,
            }
        }
        self.records.insert(id.to_owned(), members);
        if let Some(tag) = record["name"].as_str().filter(|name| !name.is_empty()) {
            self.tags.insert(id.to_owned(), tag.to_owned());
        }
        if let (Some(tag @ ("struct" | "union")), Some(name)) = (
            record["tagUsed"].as_str(),
            record["name"].as_str().filter(|name| !name.is_empty()),
        ) {
            let spelling = format!("{tag} {name}");
            match self.named.get(&spelling) {
                None => {
                    self.named.insert(spelling, Some(id.to_owned()));
                }
                Some(Some(existing)) if existing == id => {}
                Some(_) => {
                    self.named.insert(spelling, None);
                }
            }
        }
    }

    fn typedef(&mut self, node: &Value) {
        let (Some(id), Some(name)) = (node["id"].as_str(), node["name"].as_str()) else {
            return;
        };
        let mut cursor = children(node).first();
        let target = loop {
            let Some(inner) = cursor else {
                break Target::Type(node["type"].clone());
            };
            match kind(inner) {
                "ElaboratedType" | "ParenType" => cursor = children(inner).first(),
                "RecordType" => match inner["decl"]["id"].as_str() {
                    Some(record) => {
                        break Target::Record {
                            id: record.to_owned(),
                            tag: tagged_record_spelling(&inner["type"]),
                        };
                    }
                    None => break Target::Type(node["type"].clone()),
                },
                "EnumType" => break Target::Enum,
                "TypedefType" => match inner["decl"]["id"].as_str() {
                    Some(alias) if alias != id => break Target::Alias(alias.to_owned()),
                    _ => break Target::Type(node["type"].clone()),
                },
                _ => break Target::Type(node["type"].clone()),
            }
        };
        self.typedefs.insert(id.to_owned(), target);
        let function = crate::function_typedef_pointer::declares_function_type(node);
        self.function_typedefs
            .entry(name.to_owned())
            .and_modify(|every| *every = *every && function)
            .or_insert(function);
        match self.typedef_names.get(name) {
            None => {
                self.typedef_names
                    .insert(name.to_owned(), Some(id.to_owned()));
            }
            Some(Some(existing)) if existing == id => {}
            Some(previous) => {
                let every = self.repeated_typedefs.entry(name.to_owned()).or_default();
                every.extend(previous.clone());
                every.push(id.to_owned());
                self.typedef_names.insert(name.to_owned(), None);
            }
        }
    }

    /// The class of the complete record `id` (an unnamed record defined
    /// inline in a declaration).
    pub(crate) fn record_class_of(&self, id: &str) -> TypeClass {
        self.record_class(id, 0)
    }

    /// The class of the type of a Clang node (`node["type"]`).
    pub(crate) fn class_of(&self, node: &Value) -> TypeClass {
        match self.class_of_type(&node["type"], 0) {
            TypeClass::Unread
                if !qual(node)
                    .is_some_and(|text| text.contains("volatile") || text.contains("_Atomic")) =>
            {
                match self.inline_record_of(node) {
                    Some(id) => self.record_class(id, 1),
                    None => TypeClass::Unread,
                }
            }
            other => other,
        }
    }

    fn class_of_type(&self, ty: &Value, depth: usize) -> TypeClass {
        let Some(text) = ty["desugaredQualType"]
            .as_str()
            .or_else(|| ty["qualType"].as_str())
        else {
            return TypeClass::Unread;
        };
        self.class_of_text(text, ty["typeAliasDeclId"].as_str(), depth)
    }

    fn class_of_text(&self, text: &str, alias: Option<&str>, depth: usize) -> TypeClass {
        if depth > DEPTH || text.contains("volatile") || text.contains("_Atomic") {
            return TypeClass::Unread;
        }
        let text = text.trim();
        if text.contains("(*") || text.contains("(^") {
            return TypeClass::Pointer;
        }
        if text.ends_with(']') {
            let Some(open) = text.find('[') else {
                return TypeClass::Unread;
            };
            let element = self.class_of_text(&text[..open], None, depth + 1);
            return match element {
                TypeClass::Scalar | TypeClass::Pointer | TypeClass::Unread => element,
                record => record,
            };
        }
        if text.ends_with('*') {
            return TypeClass::Pointer;
        }
        if scalar_words(text) {
            return TypeClass::Scalar;
        }
        let bare = strip_qualifiers(text);
        if bare.starts_with("enum ") && !bare.contains('(') {
            return TypeClass::Scalar;
        }
        if let Some(alias) = alias {
            return self.typedef_class(alias, depth + 1);
        }
        if bare.starts_with("struct ") || bare.starts_with("union ") {
            return match self.named.get(bare) {
                Some(Some(record)) => self.record_class(record, depth + 1),
                _ => TypeClass::Unread,
            };
        }
        if bare
            .bytes()
            .all(|byte| byte == b'_' || byte.is_ascii_alphanumeric())
        {
            return match self.typedef_names.get(bare) {
                Some(Some(typedef)) => self.typedef_class(typedef, depth + 1),
                _ => TypeClass::Unread,
            };
        }
        TypeClass::Unread
    }

    /// Card CG10-READER-GAPS (rule 71b): whether every declaration of the
    /// typedef `name` is directly a function type.
    pub(crate) fn function_typedef(&self, name: &str) -> bool {
        self.function_typedefs.get(name).copied().unwrap_or(false)
    }

    /// Card CG10-READER-GAPS (rule 71a): whether `name` is the one typedef
    /// of the unit by that name and names a builtin scalar or an enumeration.
    pub(crate) fn scalar_typedef(&self, name: &str) -> bool {
        matches!(self.typedef_names.get(name), Some(Some(id))
            if self.typedef_class(id, 1) == TypeClass::Scalar)
    }

    /// Card E1-S1 (`MPACK-STRUCT-RESULT-BY-VALUE`): whether `spelling`
    /// (`struct TAG`, `union TAG`, or a typedef name) resolves in this unit to
    /// a complete record whose members are transitively scalar-only
    /// (`TypeClass::CustodyFree`). Any pointer-bearing, incomplete, ambiguous,
    /// `volatile`/`_Atomic`, or unread type returns `false` (fail-closed).
    pub(crate) fn is_custody_free_record_spelling(&self, spelling: &str) -> bool {
        self.class_of_text(spelling, None, 0) == TypeClass::CustodyFree
    }

    fn typedef_class(&self, id: &str, depth: usize) -> TypeClass {
        if depth > DEPTH {
            return TypeClass::Unread;
        }
        match self.typedefs.get(id) {
            Some(Target::Record { id: record, .. }) => self.record_class(record, depth + 1),
            Some(Target::Enum) => TypeClass::Scalar,
            Some(Target::Alias(alias)) => self.typedef_class(alias, depth + 1),
            Some(Target::Type(ty)) => self.class_of_type(ty, depth + 1),
            None => TypeClass::Unread,
        }
    }

    fn record_class(&self, id: &str, depth: usize) -> TypeClass {
        if depth > DEPTH {
            return TypeClass::Unread;
        }
        let Some(members) = self.records.get(id) else {
            return TypeClass::Unread;
        };
        TypeClass::join(members.iter().map(|member| match &member.inline {
            Some(inline) => self.record_class(inline, depth + 1),
            None => self.class_of_type(&member.ty, depth + 1),
        }))
    }
}

/// What a type is to a store of a whole value of it.
#[derive(PartialEq, Eq)]
enum Stored<'a> {
    /// No record: the store names its place.
    Plain,
    /// The complete record of this id.
    Record(&'a str),
    /// A record this reader does not resolve.
    Unread,
}

/// What the pointee of a pointer type resolves to for [`AggregateFacts::pointee_reaches`].
#[derive(PartialEq, Eq)]
enum PointeeTarget<'a> {
    /// Not a record (`void`, scalar, enum, function, or another pointer).
    Plain,
    /// A complete record definition in this translation unit.
    Complete(&'a str),
    /// A named `struct TAG` or `union TAG` with no complete definition in this
    /// translation unit (and no conflicting definitions).
    Opaque(&'a str),
    /// Ambiguous, unreadable, or unresolved unnamed record (fail-closed).
    Unread,
}

impl AggregateFacts {
    /// Card **UNREAD-MEMBER-SPELLINGS** (`QCore.DeclaredMemberAddress.holds`)
    /// and **DECLARED-MEMBER-STORE-UNNAMED-RECORD**: whether a store of a
    /// whole value of `node`'s type writes a member `declared(tag, name, type)`
    /// accepts, in the record or in a record it embeds. A record that is not
    /// read may hold one; an inline unnamed member record is resolved through
    /// its `MemberExpr`'s `referencedMemberDecl`.
    pub(crate) fn store_reaches(
        &self,
        node: &Value,
        declared: &dyn Fn(Option<&str>, &str, &Value) -> bool,
    ) -> bool {
        match self.stored(&node["type"], 0) {
            Stored::Plain => false,
            Stored::Record(id) => self.record_reaches(id, declared, 1),
            Stored::Unread => match self.inline_record_of(node) {
                Some(id) => self.record_reaches(id, declared, 1),
                None => true,
            },
        }
    }

    /// Card **DECLARED-MEMBER-STORE-UNNAMED-RECORD**: resolve the inline
    /// unnamed `RecordDecl` id for a `MemberExpr` (through parentheses and
    /// array subscripts on an inline array member) using Clang's
    /// `referencedMemberDecl`.
    fn inline_record_of(&self, node: &Value) -> Option<&str> {
        let mut cursor = node;
        for _ in 0..DEPTH {
            match kind(cursor) {
                "ParenExpr" => {
                    cursor = children(cursor).first()?;
                }
                "ImplicitCastExpr"
                    if matches!(
                        cursor["castKind"].as_str(),
                        Some("ArrayToPointerDecay" | "LValueToRValue" | "NoOp")
                    ) =>
                {
                    cursor = children(cursor).first()?;
                }
                "ArraySubscriptExpr" => {
                    cursor = children(cursor).iter().find(|child| {
                        kind(child) == "ImplicitCastExpr"
                            && child["castKind"].as_str() == Some("ArrayToPointerDecay")
                    })?;
                }
                "MemberExpr" => {
                    let field = cursor["referencedMemberDecl"].as_str()?;
                    return self.field_inline.get(field).map(String::as_str);
                }
                _ => return None,
            }
        }
        None
    }

    /// Card DECLARED-MEMBER-FILLED-BY-CALLEE: whether `name` is declared to
    /// return new untyped memory.
    pub(crate) fn allocates(&self, name: &str) -> bool {
        self.allocators.contains(name)
    }

    fn record_function_return(&mut self, function: &Value) {
        let Some(name) = function["name"].as_str() else {
            return;
        };
        let Some(ret) = Self::function_return_type_text(function) else {
            return;
        };
        match self.function_return_types.get_mut(name) {
            Some(existing) => {
                if existing.as_deref() != Some(ret.as_str()) {
                    *existing = None;
                }
            }
            None => {
                self.function_return_types
                    .insert(name.to_owned(), Some(ret));
            }
        }
    }

    fn function_return_type_text(function: &Value) -> Option<String> {
        let ty = function["type"]["desugaredQualType"]
            .as_str()
            .or_else(|| function["type"]["qualType"].as_str())?;
        let (ret, _) = ty.split_once('(')?;
        Some(ret.trim().to_owned())
    }

    fn pointed_tag_from_text(&self, text: &str) -> Option<String> {
        let (pointee, rest) = text.rsplit_once('*')?;
        if !rest.split_whitespace().all(|word| {
            matches!(
                word,
                "const" | "restrict" | "volatile" | "_Nonnull" | "_Nullable"
            )
        }) {
            return None;
        }
        let pointee = pointee.trim();
        if let Some(ClangPointee::Record(id)) = self.record_spelled(pointee)
            && let Some(tag) = self.tags.get(&id)
        {
            return Some(tag.clone());
        }
        let words: Vec<&str> = pointee
            .split_whitespace()
            .filter(|w| !matches!(*w, "const" | "volatile" | "restrict" | "_Atomic"))
            .collect();
        match words.as_slice() {
            ["struct", name] => Some((*name).to_owned()),
            _ => None,
        }
    }

    /// Card NEW-RECORD-CELL-GUARD-NOT-CHECKED (rule 38c): whether `callee` is
    /// declared in C to return a pointer to `struct tag`. Raw allocators
    /// returning `void *` return `false`.
    pub(crate) fn returns_record_pointer(&self, callee: &str, tag: &str) -> bool {
        self.function_return_types
            .get(callee)
            .and_then(Option::as_deref)
            .and_then(|ret| self.pointed_tag_from_text(ret))
            .is_some_and(|ret_tag| ret_tag == tag)
    }

    /// Card NEW-RECORD-CELL-GUARD-NOT-CHECKED (rule 38c): the record tag the
    /// enclosing `FunctionDecl` returns a pointer to, if any.
    pub(crate) fn return_record_tag(&self, function: &Value) -> Option<String> {
        let ret = Self::function_return_type_text(function)?;
        self.pointed_tag_from_text(&ret)
    }

    /// Card NEW-RECORD-CELL-GUARD-NOT-CHECKED (rule 38c): every record tag
    /// embedded by value inside `struct tag` (excluding `tag` itself) that
    /// satisfies `predicate`, paired with its member path.
    pub(crate) fn embedded_record_tags(
        &self,
        tag: &str,
        predicate: &dyn Fn(&str) -> bool,
    ) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let Some(Some(id)) = self.named.get(&format!("struct {tag}")) else {
            return out;
        };
        self.collect_embedded_tags(id, "", predicate, 0, &mut out);
        out
    }

    fn collect_embedded_tags(
        &self,
        record_id: &str,
        prefix: &str,
        predicate: &dyn Fn(&str) -> bool,
        depth: usize,
        out: &mut Vec<(String, String)>,
    ) {
        if depth > 8 {
            return;
        }
        let Some(members) = self.records.get(record_id) else {
            return;
        };
        for member in members {
            let text = member.ty["desugaredQualType"]
                .as_str()
                .or_else(|| member.ty["qualType"].as_str())
                .unwrap_or_default();
            // Skip pointer members: only value-embedded records live inside
            // this record's storage.
            if text.contains('*') {
                continue;
            }
            let base = text.split('[').next().unwrap_or(text).trim();
            let Stored::Record(child_id) = self.stored_text(base, member.inline.as_deref(), 0)
            else {
                continue;
            };
            let path = if member.name.is_empty() {
                prefix.to_owned()
            } else if prefix.is_empty() {
                member.name.clone()
            } else {
                format!("{prefix}.{}", member.name)
            };
            if let Some(child_tag) = self.tags.get(child_id)
                && predicate(child_tag)
            {
                out.push((path.clone(), child_tag.clone()));
            }
            self.collect_embedded_tags(child_id, &path, predicate, depth + 1, out);
        }
    }

    fn record_function_params(&mut self, function: &Value) {
        let Some(name) = function["name"].as_str() else {
            return;
        };
        let entry = self
            .function_param_types
            .entry(name.to_owned())
            .or_default();
        for (position, param) in children(function)
            .iter()
            .filter(|child| kind(child) == "ParmVarDecl")
            .enumerate()
        {
            if entry.len() <= position {
                entry.resize_with(position + 1, BTreeSet::new);
            }
            if let Some(ty) = param["type"]["desugaredQualType"]
                .as_str()
                .or_else(|| param["type"]["qualType"].as_str())
            {
                entry[position].insert(ty.to_owned());
            }
        }
    }

    /// Card **DECLARED-MEMBER-UNREAD-POINTEE**: opaque (incomplete) record tags
    /// pointed to by parameter `position` of `function` across its C
    /// declarations.
    pub(crate) fn param_opaque_tags(&self, function: &str, position: usize) -> Vec<String> {
        let Some(types) = self
            .function_param_types
            .get(function)
            .and_then(|params| params.get(position))
        else {
            return Vec::new();
        };
        let mut tags = Vec::new();
        for text in types {
            let Some(pointee) = Self::extract_pointee(text) else {
                continue;
            };
            if let PointeeTarget::Opaque(tag) = self.pointee_target(pointee, None, 0) {
                tags.push(tag.to_owned());
            }
        }
        tags
    }

    /// Card **DECLARED-MEMBER-UNREAD-POINTEE**: whether any C declaration of
    /// `function` gives parameter `position` a `void *` (or typedef-to-`void *`)
    /// type.
    pub(crate) fn param_has_void_pointer(&self, function: &str, position: usize) -> bool {
        let Some(types) = self
            .function_param_types
            .get(function)
            .and_then(|params| params.get(position))
        else {
            return false;
        };
        types.iter().any(|text| {
            text.rsplit_once('*').is_some_and(|(pointee, rest)| {
                rest.split_whitespace().all(|word| {
                    matches!(
                        word,
                        "const" | "restrict" | "volatile" | "_Nonnull" | "_Nullable"
                    )
                }) && self.is_void_spelled_at(pointee.trim(), 0)
            })
        })
    }

    fn extract_pointee(text: &str) -> Option<&str> {
        // `struct s (*)[2]`: the elements of the array.
        let pointee = match text.split_once("(*") {
            Some((element, rest)) if rest.trim_start_matches(')').starts_with('[') => element,
            Some(_) => return None,
            None => {
                let (pointee, qualifiers) = text.rsplit_once('*')?;
                if qualifiers.contains(')') {
                    return None;
                }
                pointee
            }
        };
        if pointee.contains('*') {
            return None;
        }
        Some(pointee.trim())
    }

    /// [`Self::store_reaches`] for the object a pointer of type `ty` points
    /// to. A type that is no pointer, and a pointer to `void`, a scalar, a
    /// function or another pointer, reaches nothing.
    ///
    /// Card **DECLARED-MEMBER-UNREAD-POINTEE**:
    /// - Unnamed record pointees (`struct (unnamed ... at FILE:LINE:COL) *`)
    ///   resolve via `unnamed_by_place` to their complete `RecordDecl` when
    ///   unambiguous; unresolved or ambiguous unnamed records fail closed.
    /// - Opaque (forward-declared, incomplete) named record pointees
    ///   (`struct cfl_arena *`, `OPENSSL_STACK *`) resolve to
    ///   `PointeeTarget::Opaque(tag)` when the unit has no complete definition
    ///   for that tag (and no conflicting definitions). They reach a declared
    ///   member iff `declared(Some(tag), "", &Value::Null)` accepts that
    ///   incomplete tag (e.g. a declared protocol record that is itself
    ///   incomplete, or a counted-user contract whose parameter is that
    ///   incomplete tag or `void *`); otherwise a distinct opaque tag cannot
    ///   alias a complete named declared record under C11 tag distinctness.
    pub(crate) fn pointee_reaches(
        &self,
        ty: &Value,
        declared: &dyn Fn(Option<&str>, &str, &Value) -> bool,
    ) -> bool {
        let Some(text) = ty["desugaredQualType"]
            .as_str()
            .or_else(|| ty["qualType"].as_str())
        else {
            return false;
        };
        let Some(pointee) = Self::extract_pointee(text) else {
            return false;
        };
        match self.pointee_target(pointee, None, 0) {
            PointeeTarget::Plain => false,
            PointeeTarget::Unread => true,
            PointeeTarget::Complete(id) => self.record_reaches(id, declared, 1),
            PointeeTarget::Opaque(tag) => declared(Some(tag), "", &Value::Null),
        }
    }

    fn pointee_target<'a>(
        &'a self,
        text: &'a str,
        alias: Option<&str>,
        depth: usize,
    ) -> PointeeTarget<'a> {
        if depth > DEPTH {
            return PointeeTarget::Unread;
        }
        let element = text.split('[').next().unwrap_or_default().trim();
        if let Some(inner) = element
            .strip_prefix("_Atomic(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            return self.pointee_target(inner, alias, depth + 1);
        }
        if let Some((tag, rest)) = split_unnamed_tag(element) {
            let prefix = &element[..element.len() - tag.len() - rest.len()];
            if prefix.contains(['*', '(']) || rest.contains(['*', '(']) {
                return PointeeTarget::Plain;
            }
            return match unnamed_record_place(element).and_then(|(tag_kind, place)| {
                self.unnamed_by_place
                    .get(&(tag_kind.to_owned(), place.to_owned()))
            }) {
                Some(Some(id)) => PointeeTarget::Complete(id),
                _ => PointeeTarget::Unread,
            };
        }
        if element.contains(['*', '(']) {
            return PointeeTarget::Plain;
        }
        let words = element
            .split_whitespace()
            .filter(|word| !matches!(*word, "const" | "volatile" | "restrict" | "_Atomic"))
            .collect::<Vec<_>>();
        if let Some(alias) = alias.filter(|alias| self.typedefs.contains_key(*alias)) {
            return self.pointee_alias(alias, depth + 1);
        }
        match words.as_slice() {
            ["struct" | "union", tag] => match self.named.get(&words.join(" ")) {
                Some(Some(record)) => PointeeTarget::Complete(record),
                Some(None) => PointeeTarget::Unread,
                None => PointeeTarget::Opaque(tag),
            },
            ["struct" | "union", ..] => PointeeTarget::Unread,
            [name] => match self.typedef_names.get(*name) {
                Some(Some(typedef)) => self.pointee_alias(typedef, depth + 1),
                Some(None) => self.pointee_repeated_alias(name, depth + 1),
                None => PointeeTarget::Plain,
            },
            _ => PointeeTarget::Plain,
        }
    }

    fn pointee_repeated_alias(&self, name: &str, depth: usize) -> PointeeTarget<'_> {
        let mut every = self
            .repeated_typedefs
            .get(name)
            .into_iter()
            .flatten()
            .map(|id| self.pointee_alias(id, depth));
        match every.next() {
            Some(first) if every.all(|other| other == first) => first,
            _ => PointeeTarget::Unread,
        }
    }

    fn pointee_alias(&self, id: &str, depth: usize) -> PointeeTarget<'_> {
        if depth > DEPTH {
            return PointeeTarget::Unread;
        }
        match self.typedefs.get(id) {
            Some(Target::Record { id: record, tag }) => {
                if self.records.contains_key(record) {
                    PointeeTarget::Complete(record)
                } else if let Some(tag_spelling) = tag {
                    self.pointee_target(tag_spelling, None, depth + 1)
                } else {
                    PointeeTarget::Unread
                }
            }
            Some(Target::Enum) => PointeeTarget::Plain,
            Some(Target::Alias(alias)) => self.pointee_alias(alias, depth + 1),
            Some(Target::Type(ty)) => {
                let text = ty["desugaredQualType"]
                    .as_str()
                    .or_else(|| ty["qualType"].as_str())
                    .unwrap_or_default();
                self.pointee_target(text, ty["typeAliasDeclId"].as_str(), depth + 1)
            }
            None => PointeeTarget::Unread,
        }
    }

    fn type_reaches(
        &self,
        ty: &Value,
        declared: &dyn Fn(Option<&str>, &str, &Value) -> bool,
        depth: usize,
    ) -> bool {
        match self.stored(ty, depth) {
            Stored::Plain => false,
            Stored::Unread => true,
            Stored::Record(id) => self.record_reaches(id, declared, depth + 1),
        }
    }

    fn record_reaches(
        &self,
        id: &str,
        declared: &dyn Fn(Option<&str>, &str, &Value) -> bool,
        depth: usize,
    ) -> bool {
        let Some(members) = self.records.get(id).filter(|_| depth <= DEPTH) else {
            return true;
        };
        let tag = self.tags.get(id).map(String::as_str);
        members
            .iter()
            .any(|member| self.member_reaches(tag, member, declared, depth))
    }

    fn member_reaches(
        &self,
        tag: Option<&str>,
        member: &Member,
        declared: &dyn Fn(Option<&str>, &str, &Value) -> bool,
        depth: usize,
    ) -> bool {
        declared(tag, &member.name, &member.ty)
            || match &member.inline {
                Some(inline) => self.record_reaches(inline, declared, depth + 1),
                None => self.type_reaches(&member.ty, declared, depth + 1),
            }
    }

    /// The members of the union `field` belongs to but itself, with the
    /// union's tag. Empty for a member of a struct.
    fn union_peers(&self, field: &str) -> impl Iterator<Item = (Option<&str>, &Member)> {
        let union = self.unions.get(field);
        let tag = union.and_then(|id| self.tags.get(id)).map(String::as_str);
        union
            .and_then(|id| self.records.get(id))
            .into_iter()
            .flatten()
            .filter(move |member| member.id != field)
            .map(move |member| (tag, member))
    }

    /// Card DECLARED-MEMBER-WRITTEN-THROUGH-ANOTHER-TYPE: whether a member
    /// that shares a union with the member `field` is declared, or holds a
    /// declared one at any depth.
    pub(crate) fn peer_reaches(
        &self,
        field: &str,
        declared: &dyn Fn(Option<&str>, &str, &Value) -> bool,
    ) -> bool {
        self.union_peers(field)
            .any(|(tag, member)| self.member_reaches(tag, member, declared, 0))
    }

    /// The names a place can continue with where `field` stands, for the
    /// members that share a union with it. An unnamed member gives its own.
    pub(crate) fn peer_names(&self, field: &str) -> BTreeSet<&str> {
        let mut names = BTreeSet::new();
        for (_, member) in self.union_peers(field) {
            self.names_of(member, &mut names, 0);
        }
        names
    }

    fn names_of<'a>(&'a self, member: &'a Member, names: &mut BTreeSet<&'a str>, depth: usize) {
        if !member.name.is_empty() {
            names.insert(&member.name);
        } else if let Some(inner) = member.inline.as_ref().and_then(|id| self.records.get(id))
            && depth <= DEPTH
        {
            for member in inner {
                self.names_of(member, names, depth + 1);
            }
        }
    }

    fn stored(&self, ty: &Value, depth: usize) -> Stored<'_> {
        let text = ty["desugaredQualType"]
            .as_str()
            .or_else(|| ty["qualType"].as_str())
            .unwrap_or_default();
        self.stored_text(text, ty["typeAliasDeclId"].as_str(), depth)
    }

    fn stored_text(&self, text: &str, alias: Option<&str>, depth: usize) -> Stored<'_> {
        if depth > DEPTH {
            return Stored::Unread;
        }
        // An array stores its elements; a pointer to one is a scalar.
        let element = text.split('[').next().unwrap_or_default().trim();
        if let Some(inner) = element
            .strip_prefix("_Atomic(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            return self.stored_text(inner, alias, depth + 1);
        }
        // Clang spells an unnamed record `struct (unnamed at FILE:LINE:COLUMN)`
        // or `(anonymous at FILE:LINE:COLUMN)`.
        let named = match split_unnamed_tag(element) {
            Some((tag, rest)) => {
                let prefix = &element[..element.len() - tag.len() - rest.len()];
                if prefix.contains(['*', '(']) || rest.contains(['*', '(']) {
                    return Stored::Plain;
                }
                ""
            }
            None => element,
        };
        if named.contains(['*', '(']) {
            return Stored::Plain;
        }
        let words = element
            .split_whitespace()
            .filter(|word| !matches!(*word, "const" | "volatile" | "restrict" | "_Atomic"))
            .collect::<Vec<_>>();
        if let Some(alias) = alias.filter(|alias| self.typedefs.contains_key(*alias)) {
            return self.stored_alias(alias, depth + 1);
        }
        match words.as_slice() {
            ["struct" | "union", _] => match self.named.get(&words.join(" ")) {
                Some(Some(record)) => Stored::Record(record),
                _ => Stored::Unread,
            },
            ["struct" | "union", ..] => Stored::Unread,
            [name] => match self.typedef_names.get(*name) {
                Some(Some(typedef)) => self.stored_alias(typedef, depth + 1),
                Some(None) => self.stored_repeated(name, depth + 1),
                // A builtin's name.
                None => Stored::Plain,
            },
            _ => Stored::Plain,
        }
    }

    /// A typedef name with several declarations: C11 6.7p3 lets one scope
    /// repeat it for the same type, and another scope give it another. What
    /// all of them agree on holds whichever is in scope.
    fn stored_repeated(&self, name: &str, depth: usize) -> Stored<'_> {
        let mut every = self
            .repeated_typedefs
            .get(name)
            .into_iter()
            .flatten()
            .map(|id| self.stored_alias(id, depth));
        match every.next() {
            Some(first) if every.all(|other| other == first) => first,
            _ => Stored::Unread,
        }
    }

    fn stored_alias(&self, id: &str, depth: usize) -> Stored<'_> {
        if depth > DEPTH {
            return Stored::Unread;
        }
        match self.typedefs.get(id) {
            Some(Target::Record { id: record, .. }) => Stored::Record(record),
            Some(Target::Enum) => Stored::Plain,
            Some(Target::Alias(alias)) => self.stored_alias(alias, depth + 1),
            Some(Target::Type(ty)) => self.stored(ty, depth + 1),
            None => Stored::Unread,
        }
    }
}

/// Card **MAY-ALIAS-TYPEDEF-RECORD** (rule 5f): the record a type is one
/// pointer to, as Clang's tree gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ClangPointee {
    /// The definition's id, the place Clang prints for one with no tag, or
    /// the tag of a record this unit does not define.
    Record(String),
    /// Possibly a record, and not read which.
    Unread,
}

impl AggregateFacts {
    /// The record `ty` is exactly one pointer to. Clang prints `S *` for a
    /// typedef `S` of a record and gives it no desugared spelling, so the
    /// name is resolved by the unit's typedef declarations. `None` for every
    /// other type.
    pub(crate) fn pointed_record(&self, ty: &Value) -> Option<ClangPointee> {
        let text = ty["desugaredQualType"]
            .as_str()
            .or_else(|| ty["qualType"].as_str())?;
        let (pointee, rest) = text.rsplit_once('*')?;
        rest.split_whitespace()
            .all(|word| {
                matches!(
                    word,
                    "const" | "restrict" | "volatile" | "_Nonnull" | "_Nullable"
                )
            })
            .then_some(())?;
        self.record_spelled(pointee.trim())
    }

    /// Card **MAY-ALIAS-VOID-RELEASE**: whether `ty` is exactly one pointer to
    /// `void` (possibly qualified or spelled through a typedef, including a
    /// typedef of `void` itself such as `typedef void V; V *v;`).
    pub(crate) fn is_void_pointer(&self, ty: &Value) -> bool {
        let Some(text) = ty["desugaredQualType"]
            .as_str()
            .or_else(|| ty["qualType"].as_str())
        else {
            return false;
        };
        let Some((pointee, rest)) = text.rsplit_once('*') else {
            return false;
        };
        if !rest.split_whitespace().all(|word| {
            matches!(
                word,
                "const" | "restrict" | "volatile" | "_Nonnull" | "_Nullable"
            )
        }) {
            return false;
        }
        self.is_void_spelled_at(pointee.trim(), 0)
    }

    fn is_void_spelled_at(&self, text: &str, depth: usize) -> bool {
        if depth > DEPTH || text.contains(['*', '(', '[']) {
            return false;
        }
        let words = text
            .split_whitespace()
            .filter(|word| !matches!(*word, "const" | "volatile" | "restrict" | "_Atomic"))
            .collect::<Vec<_>>();
        match words.as_slice() {
            ["void"] => true,
            [name] => match self.typedef_names.get(*name) {
                Some(Some(id)) => self.is_void_alias(id, depth),
                _ => false,
            },
            _ => false,
        }
    }

    fn is_void_alias(&self, id: &str, depth: usize) -> bool {
        if depth > DEPTH {
            return false;
        }
        match self.typedefs.get(id) {
            Some(Target::Alias(alias)) => self.is_void_alias(alias, depth + 1),
            Some(Target::Type(ty)) => {
                let Some(text) = ty["desugaredQualType"]
                    .as_str()
                    .or_else(|| ty["qualType"].as_str())
                else {
                    return false;
                };
                self.is_void_spelled_at(text, depth + 1)
            }
            _ => false,
        }
    }

    /// The record the type `text` itself is.
    pub(crate) fn record_spelled(&self, text: &str) -> Option<ClangPointee> {
        self.record_spelled_at(text, 0)
    }

    fn record_spelled_at(&self, text: &str, depth: usize) -> Option<ClangPointee> {
        let words = text
            .split_whitespace()
            .filter(|word| !matches!(*word, "const" | "volatile" | "restrict" | "_Atomic"))
            .collect::<Vec<_>>();
        // A record with no tag: `struct (unnamed at FILE:LINE:COLUMN)`.
        if matches!(words.as_slice(), ["struct" | "union", place, ..]
            if place.starts_with("(unnamed") || place.starts_with("(anonymous"))
        {
            return text
                .ends_with(')')
                .then(|| ClangPointee::Record(words.join(" ")));
        }
        if text.starts_with("_Atomic(") || text.starts_with("typeof") {
            return Some(ClangPointee::Unread);
        }
        if text.contains(['*', '(', '[']) {
            return None;
        }
        match words.as_slice() {
            ["struct" | "union", _] => Some(match self.named.get(&words.join(" ")) {
                Some(Some(id)) => ClangPointee::Record(id.clone()),
                Some(None) => ClangPointee::Unread,
                // No definition here has this tag, so it is none of those.
                None => ClangPointee::Record(words.join(" ")),
            }),
            [name] => match self.typedef_names.get(*name) {
                Some(Some(id)) => self.alias_record(id, depth),
                Some(None) => self.repeated_alias_record(name, depth),
                // A builtin's name.
                None => None,
            },
            _ => None,
        }
    }

    /// Card **MAY-ALIAS-REPEATED-TYPEDEF-UNREAD**: a typedef name declared
    /// more than once resolves when every declaration resolves to the same
    /// pointee; any disagreement or missing declaration stays `Unread`.
    fn repeated_alias_record(&self, name: &str, depth: usize) -> Option<ClangPointee> {
        let mut every = self
            .repeated_typedefs
            .get(name)
            .into_iter()
            .flatten()
            .map(|id| self.alias_record(id, depth));
        match every.next() {
            Some(first) if every.all(|other| other == first) => first,
            _ => Some(ClangPointee::Unread),
        }
    }

    /// The object type the typedef `id` names, itself no pointer or array.
    fn alias_record(&self, id: &str, depth: usize) -> Option<ClangPointee> {
        if depth > DEPTH {
            return Some(ClangPointee::Unread);
        }
        match self.typedefs.get(id) {
            Some(Target::Record { id: record, tag }) => {
                if self.records.contains_key(record) {
                    Some(ClangPointee::Record(record.clone()))
                } else if let Some(tag) = tag {
                    self.record_spelled_at(tag, depth + 1)
                } else {
                    Some(ClangPointee::Unread)
                }
            }
            Some(Target::Alias(alias)) => self.alias_record(alias, depth + 1),
            Some(Target::Enum) => None,
            // `typedef const struct s S;`, a pointer, an array, `typeof`.
            Some(Target::Type(ty)) => {
                let text = ty["desugaredQualType"]
                    .as_str()
                    .or_else(|| ty["qualType"].as_str())?;
                self.record_spelled_at(text, depth + 1)
            }
            None => Some(ClangPointee::Unread),
        }
    }
}

/// The `struct TAG` or `union TAG` spelling of a Clang `RecordType`, when the
/// record has a tag (never an unnamed or anonymous record).
fn tagged_record_spelling(ty: &Value) -> Option<String> {
    let text = ty["desugaredQualType"]
        .as_str()
        .or_else(|| ty["qualType"].as_str())?;
    let words = text.split_whitespace().collect::<Vec<_>>();
    match words.as_slice() {
        [tag @ ("struct" | "union"), name]
            if !name.is_empty()
                && !name.starts_with('(')
                && name
                    .bytes()
                    .all(|byte| byte == b'_' || byte.is_ascii_alphanumeric()) =>
        {
            Some(format!("{tag} {name}"))
        }
        _ => None,
    }
}

fn strip_qualifiers(mut text: &str) -> &str {
    loop {
        let before = text;
        for qualifier in ["const ", "restrict "] {
            text = text.trim_start_matches(qualifier);
        }
        text = text.trim_end_matches(" const").trim();
        if text == before {
            return text;
        }
    }
}

/// A builtin arithmetic type spelled with its keywords only.
fn scalar_words(text: &str) -> bool {
    let mut any = false;
    for word in text.split_whitespace() {
        match word {
            "const" | "restrict" => {}
            "signed" | "unsigned" | "short" | "long" | "char" | "int" | "float" | "double"
            | "_Bool" | "bool" | "__int128" => any = true,
            _ => return false,
        }
    }
    any
}

// ---------------------------------------------------------------------------
// Refusals and decisions (shared with `QCore.AggregateValue`)
// ---------------------------------------------------------------------------

/// Why this rule does not read a form, each by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// A copied record with a pointer member: which copy owns is unstated.
    PointerMembers,
    /// A record type this reader does not resolve.
    UnreadRecord,
    /// A copy operand that is neither a typed place nor an automatic object
    /// (a call, a conditional, a static object, …).
    CopyOperand(&'static str),
    /// The typed reader refused a place or a scalar value (W46/CG10).
    Reader,
    /// An initializer leaf that may carry an identity, by class.
    Leaf(Leaf),
    /// A form of initializer this rule does not list.
    InitializerForm(&'static str),
    /// A compound literal at a custody-taking formal.
    LiteralCustodyPosition,
    /// A compound literal whose initializer reads memory.
    LiteralReads,
    /// A compound literal at an actual of a call with no contract in force:
    /// no formal mode says the literal is only borrowed.
    UncontractedCallee,
    /// A compound literal anywhere but a whole actual of a contracted call.
    LiteralPosition,
    /// A declaration this rule does not read (static, several declarators,
    /// a non-aggregate type).
    Declaration(&'static str),
    /// No unique Clang node for the statement.
    Node,
    /// The respelled call was refused by the one application point (rule
    /// 10u), with its refusal code.
    Instantiation(String),
}

impl Refusal {
    pub(crate) fn code(&self) -> String {
        match self {
            Self::PointerMembers => "pointer-members".into(),
            Self::UnreadRecord => "unread-record".into(),
            Self::CopyOperand(what) => format!("copy-operand:{what}"),
            Self::Reader => "reader".into(),
            Self::Leaf(leaf) => format!("leaf:{}", leaf.code()),
            Self::InitializerForm(what) => format!("initializer-form:{what}"),
            Self::LiteralCustodyPosition => "literal-custody-position".into(),
            Self::LiteralReads => "literal-reads".into(),
            Self::UncontractedCallee => "literal-callee-uncontracted".into(),
            Self::LiteralPosition => "literal-position".into(),
            Self::Declaration(what) => format!("declaration:{what}"),
            Self::Node => "node".into(),
            Self::Instantiation(code) => format!("instantiation:{code}"),
        }
    }
}

/// One side of a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    /// A member, subscript or indirection the typed reader reads.
    Place,
    /// An automatic object or formal of this frame, named whole.
    Local,
    /// Anything else.
    Other,
}

impl Side {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Place => "place",
            Self::Local => "frame",
            Self::Other => "other",
        }
    }
}

/// The copy decision (M08): a pure function of the record's class and the
/// two sides. `QCore.AggregateValue.decideCopy` is the same function.
pub(crate) fn decide_copy(
    class: TypeClass,
    destination: Side,
    source: Side,
) -> Result<(), Refusal> {
    match class {
        TypeClass::CustodyFree => {}
        TypeClass::PointerBearing => return Err(Refusal::PointerMembers),
        _ => return Err(Refusal::UnreadRecord),
    }
    if destination == Side::Other {
        return Err(Refusal::CopyOperand("destination"));
    }
    if source == Side::Other {
        return Err(Refusal::CopyOperand("source"));
    }
    Ok(())
}

/// The class of one initializer leaf (M09, M10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leaf {
    /// An implicit value initialization: the zero of its type.
    Zero,
    /// A scalar value the typed reader reads.
    Scalar,
    /// A character array initialised by a string literal.
    StringArray,
    /// The null pointer constant.
    Null,
    /// A string literal decaying to a pointer (static storage).
    StringLiteral,
    /// A function designator, or its address.
    Function,
    /// A custody-free record value read as a copy.
    CustodyFreeRecord,
    /// A record value that can hold a pointer.
    PointerBearingRecord,
    /// A formal's object pointer.
    FormalPointer,
    /// Another named object pointer.
    LocalPointer,
    /// A pointer read from memory.
    PointerRead,
    /// An address (of an object, a member or an array).
    Address,
    /// A call.
    Call,
    /// A nested compound literal.
    CompoundLiteral,
    /// Anything else.
    Other,
}

impl Leaf {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::Scalar => "scalar",
            Self::StringArray => "string-array",
            Self::Null => "null",
            Self::StringLiteral => "string",
            Self::Function => "function",
            Self::CustodyFreeRecord => "custody-free-record",
            Self::PointerBearingRecord => "pointer-bearing-record",
            Self::FormalPointer => "formal-pointer",
            Self::LocalPointer => "local-pointer",
            Self::PointerRead => "pointer-read",
            Self::Address => "address",
            Self::Call => "call",
            Self::CompoundLiteral => "compound-literal",
            Self::Other => "other",
        }
    }

    /// The leaves that carry no identity. `QCore.AggregateValue.Leaf.admitted`
    /// is the same predicate.
    pub(crate) fn admitted(self) -> bool {
        matches!(
            self,
            Self::Zero
                | Self::Scalar
                | Self::StringArray
                | Self::Null
                | Self::StringLiteral
                | Self::Function
                | Self::CustodyFreeRecord
        )
    }
}

/// Where a compound literal's value or address is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiteralUse {
    /// A whole actual at a `Borrowed` formal of a contracted call.
    Borrowed,
    /// A whole actual at a custody-taking formal.
    CustodyTaking,
    /// Any other position: returned, stored, bound, nested.
    Elsewhere,
}

impl LiteralUse {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Borrowed => "borrowed",
            Self::CustodyTaking => "custody-taking",
            Self::Elsewhere => "elsewhere",
        }
    }
}

/// The compound-literal decision (M10). `QCore.AggregateValue.decideLiteral`
/// is the same function.
pub(crate) fn decide_literal(
    identity_free: bool,
    reads: bool,
    use_: LiteralUse,
) -> Result<(), Refusal> {
    match use_ {
        LiteralUse::Elsewhere => Err(Refusal::LiteralPosition),
        LiteralUse::CustodyTaking => Err(Refusal::LiteralCustodyPosition),
        LiteralUse::Borrowed if !identity_free => Err(Refusal::Leaf(Leaf::Other)),
        LiteralUse::Borrowed if reads => Err(Refusal::LiteralReads),
        LiteralUse::Borrowed => Ok(()),
    }
}

/// `(spelling, record class, destination, source, decision)`, shared with
/// `proof/QCore/AggregateValue.lean` (`copyVectors`).
#[cfg(test)]
pub(crate) const COPY_VECTORS: &[(&str, &str, &str, &str, &str)] = &[
    ("*a = *b", "custody-free", "place", "place", "admit"),
    (
        "h->value = h->value",
        "custody-free",
        "place",
        "place",
        "admit",
    ),
    ("l = *b", "custody-free", "frame", "place", "admit"),
    (
        "struct P l = b->q",
        "custody-free",
        "frame",
        "place",
        "admit",
    ),
    ("*a = l", "custody-free", "place", "frame", "admit"),
    (
        "*a = *b",
        "pointer-bearing",
        "place",
        "place",
        "pointer-members",
    ),
    (
        "struct S l = *b",
        "pointer-bearing",
        "frame",
        "place",
        "pointer-members",
    ),
    ("*a = *b", "unread", "place", "place", "unread-record"),
    (
        "*a = f()",
        "custody-free",
        "place",
        "other",
        "copy-operand:source",
    ),
    (
        "g_rec = *b",
        "custody-free",
        "other",
        "place",
        "copy-operand:destination",
    ),
];

/// `(leaf, admitted)`, shared with `copyVectors`' companion `leafVectors`.
#[cfg(test)]
pub(crate) const LEAF_VECTORS: &[(&str, bool)] = &[
    ("zero", true),
    ("scalar", true),
    ("string-array", true),
    ("null", true),
    ("string", true),
    ("function", true),
    ("custody-free-record", true),
    ("pointer-bearing-record", false),
    ("formal-pointer", false),
    ("local-pointer", false),
    ("pointer-read", false),
    ("address", false),
    ("call", false),
    ("compound-literal", false),
    ("other", false),
];

/// `(identity-free, reads, use, decision)`, shared with `literalVectors`.
#[cfg(test)]
pub(crate) const LITERAL_VECTORS: &[(bool, bool, &str, &str)] = &[
    (true, false, "borrowed", "admit"),
    (true, true, "borrowed", "literal-reads"),
    (false, false, "borrowed", "leaf:other"),
    (true, false, "custody-taking", "literal-custody-position"),
    (true, false, "elsewhere", "literal-position"),
    (false, true, "elsewhere", "literal-position"),
];

// ---------------------------------------------------------------------------
// Readers
// ---------------------------------------------------------------------------

/// Parentheses and the listed implicit or explicit casts; the casts seen.
fn peel<'a>(mut node: &'a Value, casts: &[&str]) -> (&'a Value, Vec<&'a str>) {
    let mut seen = Vec::new();
    loop {
        match kind(node) {
            "ParenExpr" => {}
            "ImplicitCastExpr" | "CStyleCastExpr" => match node["castKind"].as_str() {
                Some(cast) if casts.contains(&cast) => seen.push(cast),
                _ => return (node, seen),
            },
            _ => return (node, seen),
        }
        match children(node).first() {
            Some(inner) => node = inner,
            None => return (node, seen),
        }
    }
}

/// The class of a pointer-typed initializer leaf, from the AST only.
pub(crate) fn pointer_leaf(node: &Value) -> Leaf {
    let (inner, casts) = peel(
        node,
        &[
            "NullToPointer",
            "BitCast",
            "NoOp",
            "ArrayToPointerDecay",
            "FunctionToPointerDecay",
            "LValueToRValue",
        ],
    );
    match kind(inner) {
        "IntegerLiteral" | "GNUNullExpr"
            if casts.contains(&"NullToPointer")
                && (kind(inner) == "GNUNullExpr" || inner["value"].as_str() == Some("0")) =>
        {
            Leaf::Null
        }
        "StringLiteral" if casts.contains(&"ArrayToPointerDecay") => Leaf::StringLiteral,
        "DeclRefExpr" => match inner["referencedDecl"]["kind"].as_str() {
            Some("FunctionDecl") if casts.contains(&"FunctionToPointerDecay") => Leaf::Function,
            Some("VarDecl" | "ParmVarDecl") if casts.contains(&"ArrayToPointerDecay") => {
                Leaf::Address
            }
            Some("ParmVarDecl") => Leaf::FormalPointer,
            Some("VarDecl") => Leaf::LocalPointer,
            _ => Leaf::Other,
        },
        "UnaryOperator" if inner["opcode"].as_str() == Some("&") => {
            let operand = children(inner).first().map(|operand| peel(operand, &[]).0);
            if operand.is_some_and(|operand| {
                kind(operand) == "DeclRefExpr"
                    && operand["referencedDecl"]["kind"].as_str() == Some("FunctionDecl")
            }) {
                Leaf::Function
            } else if operand.is_some_and(|operand| kind(operand) == "CompoundLiteralExpr") {
                Leaf::CompoundLiteral
            } else {
                Leaf::Address
            }
        }
        "MemberExpr" | "ArraySubscriptExpr" => {
            if casts.contains(&"ArrayToPointerDecay") {
                Leaf::Address
            } else {
                Leaf::PointerRead
            }
        }
        "UnaryOperator" if inner["opcode"].as_str() == Some("*") => Leaf::PointerRead,
        "CallExpr" => Leaf::Call,
        "CompoundLiteralExpr" => Leaf::CompoundLiteral,
        _ => Leaf::Other,
    }
}

/// Whether `node` is a pointer-typed value (object or function pointer).
fn pointer_typed(node: &Value) -> bool {
    qual(node).is_some_and(|text| {
        let text = text.trim();
        text.ends_with('*') || text.contains("(*")
    })
}

/// The side of a copy operand; `function` is the body, for the storage of a
/// named object.
pub(crate) fn side(node: &Value, function: Option<&Value>) -> Side {
    let (inner, _) = peel(node, &["LValueToRValue", "NoOp"]);
    match kind(inner) {
        "MemberExpr" | "ArraySubscriptExpr" => Side::Place,
        "UnaryOperator" if inner["opcode"].as_str() == Some("*") => Side::Place,
        "DeclRefExpr" => {
            let Some(id) = inner["referencedDecl"]["id"].as_str() else {
                return Side::Other;
            };
            if function.is_some_and(|function| automatic_object(function, id)) {
                Side::Local
            } else {
                Side::Other
            }
        }
        _ => Side::Other,
    }
}

/// Whether `id` declares a formal or an automatic local of `function`.
pub(crate) fn automatic_object(function: &Value, id: &str) -> bool {
    fn walk(node: &Value, id: &str) -> bool {
        match kind(node) {
            "ParmVarDecl" if node["id"].as_str() == Some(id) => return true,
            "VarDecl" if node["id"].as_str() == Some(id) => {
                return node["storageClass"].is_null();
            }
            _ => {}
        }
        children(node).iter().any(|child| walk(child, id))
    }
    walk(function, id)
}

/// Read a copy `destination = source` (or a declaration whose initializer is
/// `source`, `destination` `None`) of the record type of `source` into
/// `reader`'s plan: the source's typed read and the destination's typed
/// store, each with its per-hop obligations.
pub(crate) fn read_copy(
    reader: &mut Reader<'_>,
    facts: &AggregateFacts,
    destination: Option<&Value>,
    source: &Value,
) -> Result<TypeClass, Refusal> {
    let class = facts.class_of(source);
    let function = reader.function();
    let destination_side = destination.map_or(Side::Local, |node| side(node, function));
    let source_side = side(source, function);
    decide_copy(class, destination_side, source_side)?;
    if source_side == Side::Place {
        let (place, _) = peel(source, &["LValueToRValue", "NoOp"]);
        reader.aggregate_target = true;
        reader.path(place, false, false).ok_or(Refusal::Reader)?;
    }
    if let Some(destination) = destination
        && destination_side == Side::Place
    {
        let (place, _) = peel(destination, &["NoOp"]);
        reader.aggregate_target = true;
        reader.path(place, true, false).ok_or(Refusal::Reader)?;
    }
    Ok(class)
}

/// Walk one initializer (the semantic `InitListExpr` tree, or a single value),
/// reading every scalar and custody-free record leaf into `reader`'s plan and
/// classifying every leaf.
pub(crate) fn read_initializer(
    reader: &mut Reader<'_>,
    facts: &AggregateFacts,
    node: &Value,
    leaves: &mut Vec<Leaf>,
) -> Result<(), Refusal> {
    match kind(node) {
        "InitListExpr" => {
            for child in children(node) {
                read_initializer(reader, facts, child, leaves)?;
            }
            if let Some(filler) = node["array_filler"].as_array() {
                for child in filler {
                    read_initializer(reader, facts, child, leaves)?;
                }
            }
            Ok(())
        }
        "ImplicitValueInitExpr" => {
            leaves.push(Leaf::Zero);
            Ok(())
        }
        "DesignatedInitUpdateExpr" | "NoInitExpr" | "DesignatedInitExpr" => {
            Err(Refusal::InitializerForm("designated update"))
        }
        "StringLiteral" if qual(node).is_some_and(|text| text.ends_with(']')) => {
            leaves.push(Leaf::StringArray);
            Ok(())
        }
        _ if pointer_typed(node) => {
            let leaf = pointer_leaf(node);
            leaves.push(leaf);
            if leaf.admitted() {
                Ok(())
            } else {
                Err(Refusal::Leaf(leaf))
            }
        }
        _ if reader.scalar(node) => {
            reader.expression(node).ok_or(Refusal::Reader)?;
            leaves.push(Leaf::Scalar);
            Ok(())
        }
        _ if kind(peel(node, &["LValueToRValue", "NoOp"]).0) == "CompoundLiteralExpr" => {
            leaves.push(Leaf::CompoundLiteral);
            Err(Refusal::Leaf(Leaf::CompoundLiteral))
        }
        _ => match facts.class_of(node) {
            TypeClass::CustodyFree => {
                read_copy(reader, facts, None, node)?;
                leaves.push(Leaf::CustodyFreeRecord);
                Ok(())
            }
            TypeClass::PointerBearing => {
                leaves.push(Leaf::PointerBearingRecord);
                Err(Refusal::Leaf(Leaf::PointerBearingRecord))
            }
            _ => {
                leaves.push(Leaf::Other);
                Err(Refusal::Leaf(Leaf::Other))
            }
        },
    }
}

/// The compound literal an actual denotes, and whether the actual is its
/// address (`&(T){…}`, or an array literal decaying) rather than its value.
pub(crate) fn literal_actual(actual: &Value) -> Option<&Value> {
    let (inner, casts) = peel(
        actual,
        &["BitCast", "NoOp", "LValueToRValue", "ArrayToPointerDecay"],
    );
    match kind(inner) {
        "CompoundLiteralExpr" => {
            // A value (a record read whole) or an array decaying to its first
            // element's address; either is storage the literal owns.
            let _ = casts;
            Some(inner)
        }
        "UnaryOperator" if inner["opcode"].as_str() == Some("&") => {
            let operand = peel(children(inner).first()?, &[]).0;
            (kind(operand) == "CompoundLiteralExpr").then_some(operand)
        }
        _ => None,
    }
}

/// Whether `node`'s subtree holds a compound literal.
pub(crate) fn holds_literal(node: &Value) -> bool {
    kind(node) == "CompoundLiteralExpr" || children(node).iter().any(holds_literal)
}

// ---------------------------------------------------------------------------
// String initializers (M11): recorded facts, no bound claimed
// ---------------------------------------------------------------------------

/// The byte extent and terminator fact of `char buf[N] = "…";`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StringExtent {
    /// The array's bytes (`N`, or Clang's completed bound).
    pub(crate) array_bytes: u64,
    /// The literal's bytes before its terminator, when every escape decodes.
    pub(crate) literal_bytes: Option<u64>,
}

impl StringExtent {
    /// Whether the array holds the literal's terminator: C11 6.7.9p14 stores
    /// it only when room is left.
    pub(crate) fn terminated(self) -> Option<bool> {
        self.literal_bytes.map(|bytes| bytes < self.array_bytes)
    }
}

/// The extent of a character array initialised by a string literal, from
/// the declaration's type and the literal's spelling.
pub(crate) fn string_extent(declaration: &Value, literal: &Value) -> Option<StringExtent> {
    let text = qual(declaration)?.trim();
    let element = &text[..text.find('[')?];
    if !matches!(
        strip_qualifiers(element),
        "char" | "signed char" | "unsigned char"
    ) {
        return None;
    }
    let bound = text[text.find('[')? + 1..text.rfind(']')?].trim();
    let array_bytes = bound.parse::<u64>().ok()?;
    Some(StringExtent {
        array_bytes,
        literal_bytes: literal["value"].as_str().and_then(decoded_length),
    })
}

/// The number of bytes a plain C string literal's spelling (`"…"`) denotes,
/// its terminator excluded; `None` for a prefix, a concatenation Clang did not
/// fold, or an escape this decoder does not read.
fn decoded_length(spelling: &str) -> Option<u64> {
    let body = spelling.strip_prefix('"')?.strip_suffix('"')?;
    let mut bytes = 0u64;
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            return None;
        }
        if c != '\\' {
            bytes += c.len_utf8() as u64;
            continue;
        }
        match chars.next()? {
            // `\0` alone; a longer octal escape is not decoded.
            '0' if chars.as_str().starts_with(|next: char| next.is_digit(8)) => {
                return None;
            }
            'n' | 't' | 'r' | '0' | '\\' | '\'' | '"' | 'a' | 'b' | 'f' | 'v' | '?' => bytes += 1,
            'x' => {
                let rest = chars.as_str();
                let digits = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
                if digits == 0 || digits > 2 {
                    return None;
                }
                chars = rest[digits..].chars();
                bytes += 1;
            }
            _ => return None,
        }
    }
    Some(bytes)
}

// ---------------------------------------------------------------------------
// Parity
// ---------------------------------------------------------------------------

/// Parity only: one `aggregate-value` row per consultation.
pub(crate) fn record(
    function: &str,
    line: usize,
    texts: &[&str],
    form: &str,
    outcome: &Result<(), Refusal>,
    detail: serde_json::Value,
) {
    if !crate::typed_access_path::parity_enabled() {
        return;
    }
    crate::typed_access_path::record_row(serde_json::json!({
        "function": function,
        "line": line,
        "texts": texts,
        "position": "aggregate-value",
        "form": form,
        "admitted": outcome.is_ok(),
        "refusal": outcome.as_ref().err().map(Refusal::code),
        "detail": detail,
    }));
}

#[cfg(test)]
#[path = "../tests/unit/aggregate_value.rs"]
mod tests;
