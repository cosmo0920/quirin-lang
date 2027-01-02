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

//! Card **W45-SUB-OBJECT-STORES**: stores into a sub-object through a
//! resolved, typed base.
//!
//! # What was refused
//!
//! The lexical indirect-access gate refuses every assignment whose destination
//! is a sub-object: a named `p->f`, `s.f` or `a[i]` destination, and, since
//! gateway constraint 5i (card W44-ASSIGNMENT-DESTINATION-SUFFIX-PLACE), every
//! left-hand side ending in a place the destination reader does not name
//! (`(p)->f`, `(&s)->f`, `a[i].f`). Card W43-INDIRECT-ACCESS-GENERAL's typed
//! route re-admits `p->f = e` and `s.f = e` when both sides are scalar and the
//! statement carries no call; every other sub-object store kept the refusal.
//!
//! # The rule
//!
//! One statement `DEST = VALUE` (a simple `=`, no call other than a whole
//! `VALUE`, no brace) whose gate refusal is the only reason it was refused,
//! and which no older typed route admits, is read here. Both sides must
//! resolve through declaration facts the analyzer's own reader committed to.
//!
//! **Destination** ([`read_destination`]), one selection of a member `F` of a
//! complete, unambiguous, non-`union` `struct T`:
//!
//! * `R -> F` or `( R ) -> F`, with `R` declared `T *` — a store through the
//!   pointer `R`, which keeps W43's dereference obligation;
//! * `R [ I ] . F` or `( R ) [ I ] . F`, with `R` declared `T *` (or a formal
//!   `T R [ N ]`) and `I` a scalar-only index that writes nothing — a store
//!   through `R` into the element `I`, with the same obligation (bounds are
//!   not decided);
//! * `S . F`, `( S ) . F`, `( & S ) -> F` or `A [ I ] . F`, with `S` declared
//!   `T` and `A` a local `T A [ N ]` — a store into this function's own
//!   record, which dereferences nothing.
//!
//! `T` resolves to one `struct` tag through the unit's typedefs, including a
//! typedef that defines its own `struct TAG { … }` ([`RecordRoots`], a side
//! reading that changes no declared type), and every declaration of the root
//! must agree. `F` must be a scalar member or a member holding exactly one
//! pointer (`single_pointer_field`, `void_pointer_field`,
//! `record_pointer_field`) of a complete, unambiguous, non-`union` record.
//! Casts, `(*R)`, chains, nested aggregates, typedefs the reader will not
//! resolve and undeclared roots all keep the refusal.
//!
//! **Value** ([`read_value`]):
//!
//! * into a scalar member, a scalar expression (W43's walker: literals,
//!   declared scalars, enumeration constants, scalar casts and typed scalar
//!   accesses, whose bases carry their own obligation), or (card
//!   **W44-CALL-RESULT-INDIRECT-DESTINATION**) one whole call after an
//!   optional leading scalar cast, admitted by the classifier only when
//!   `contract_is_static_none` holds;
//! * into a pointer member, the null constant, a string literal, a declared
//!   name (optionally cast) that is **not a formal parameter**, or one whole
//!   call. A formal's pointer is the caller's object: storing it links that
//!   object into a record, which a derived summary would misread as a borrow
//!   (`cfl_list_add`, `mk_list_init`), so it keeps the refusal.
//!
//! # The effect ([`super::transfer`], `SubObjectStore` arm)
//!
//! Every premise below is decided on the state at the node. When one fails the
//! node is exactly its **fallback**, the gate's own refusal: it reports the
//! refusal, keeps its write frame and, through card W44-LEAK-PIN-AUDIT's
//! refused hand-on rule, withdraws the leak claim of every identity it hands
//! on. So a store that stays refused still hands on.
//!
//! 1. The dereferenced base resolves exactly as W43's obligation requires
//!    (unbound, non-null untracked, or one exactly-live identity). A store of a
//!    pointer additionally requires the base to carry no tracked target: a
//!    member of a tracked aggregate may hold a field link, which only card
//!    O04-B08's aggregate store may rewrite.
//! 2. A scalar, null or literal value is custody-neutral. The member's place
//!    binding, if the projection holds one, is forgotten: its old fact no
//!    longer describes the member.
//! 3. A named or call-result pointer value is admitted only when it stores no
//!    identity this function tracks: no binding on any reaching path, or a
//!    binding with no target that is not unknown. **Every tracked identity —
//!    owned, derived, a caller's site, a descriptor — keeps the fallback.**
//!    Storing an owned identity into a record the caller reaches does move
//!    custody to the caller, but no summary mode states it: a derived summary
//!    would drop the obligation the caller now holds, so a caller's `Safe`
//!    would rest on a transfer it cannot see. That is the decision O04-B08
//!    (`a_store_into_a_borrowed_in_aggregate_is_never_admitted`) and
//!    W44-LEAK-PIN-AUDIT (`a_refused_store_of_the_identity_withdraws_the_leak`)
//!    pin, and this rule keeps it: the refusal hands the identity on, so no
//!    leak is claimed and the function stays `Unknown`.
//!
//! A call result is applied first (its own obligations and diagnostics are
//! the call's), bound to a temporary, decided as a named value and then
//! forgotten. The classifier admits a call value only when its contract in
//! force states a `None` result and borrows every parameter; every other
//! call keeps the refusal.
//!
//! # Composition
//!
//! * **Constraint 5i.** The destination is modelled as the sub-object it is;
//!   no name but the member's own place spelling (`R->F`, `S.F`) is ever
//!   written, and a `recs[i].name` store binds no local `name`.
//! * **Descriptors** are custody, never data: the descriptor guard
//!   (`admits_descriptor_read`) refuses this instruction whenever the
//!   statement reads a tracked descriptor, so such a store keeps the refusal.
//! * **Publication.** A root with static storage duration is not declared in
//!   the function, so it never resolves here; CTWIN-PUBLISH's refusal stands.

use crate::typed_field_access::{
    FunctionTypes, SubObjectMemberClass, TypedAccessModel, is_name, is_scalar_value_expression,
    typed_scalar_value,
};

/// Whether the stored member holds a scalar or exactly one pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MemberKind {
    Scalar,
    Pointer,
}

/// Card **W45-SUB-OBJECT-STORE-PREFIX**: how the destination's root prefix
/// obtains the record pointer it stores through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RootPrefix {
    /// Standard root (`N`, `(N)`, `(&N)`) or a matching-type struct cast
    /// `((T *)p)` where `p` is already declared `T *`.
    #[default]
    Direct,
    /// Checked `void *` cast root `((T *)p)`: `p` is declared `void *` and
    /// cast to a complete, non-union `struct T *`; requires `p` to be
    /// untracked (rule 11j).
    VoidCast,
    /// Dereference root `(*pp)` through a `T **` base whose pointee struct
    /// `T` is complete and non-union; requires both `pp` and `*pp` to resolve.
    Dereference,
}

impl RootPrefix {
    fn is_direct(&self) -> bool {
        *self == Self::Direct
    }
}

/// The destination of one admitted sub-object store.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Destination {
    /// The pointer the store dereferences (`R` of `R->F`, `R[I].F`, `R->B->F`,
    /// `((T *)R)->F`, `(*R)->F`); `None` for a store into this function's own
    /// record object.
    pub base: Option<String>,
    /// The member's place spelling, the only place the store may write.
    pub place: String,
    pub member: MemberKind,
    /// Card **W45-SUB-OBJECT-STORE-CHAIN**: intermediate `->` pointer links
    /// along a scalar chain destination (empty for single-selection stores and
    /// pure nested-aggregate `.` stores). Each entry carries full
    /// `W44-INDIRECT-CHAIN-ACCESS` link obligations at transfer time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    /// Card **W45-SUB-OBJECT-STORE-PREFIX**: root prefix kind (`Direct`,
    /// `VoidCast`, or `Dereference`).
    #[serde(default, skip_serializing_if = "RootPrefix::is_direct")]
    pub prefix: RootPrefix,
    /// Card **W45-LOCAL-POINTER-ARRAY-STORE**: true when the destination is an
    /// element of a function-local pointer array (`char *labels[N]; labels[i] = ...`).
    /// Storing into local stack storage does not escape a formal parameter into
    /// caller-owned records.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local_array: bool,
}

impl Destination {
    /// The root identifier of the destination place.
    pub fn root_name(&self) -> &str {
        let stripped = self.place.trim_start_matches('*');
        let end = stripped.find(['.', '-', '[']).unwrap_or(stripped.len());
        &stripped[..end]
    }
}

/// The stored value, as the classifier read it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StoredValue {
    /// A scalar expression; the bases its typed accesses dereference carry
    /// W43's obligation.
    Scalar { bases: Vec<String> },
    /// The null constant or a string literal: no identity at all.
    Untracked,
    /// A declared name, decided on its binding.
    Name(String),
    /// One whole contracted call with a `None` result and every parameter
    /// `Borrowed`, applied first, whose result is bound to
    /// [`STORE_TEMPORARY`] and then decided as a name.
    Call(Box<super::LegacyInstruction>),
    /// Card **W45-SUB-OBJECT-STORE-VALUE-SHAPES**: a non-owning pointer-member
    /// read (`y->g`, `s.g`, `y->a->g`) or pointer + scalar offset arithmetic
    /// (`w->op + len`, `buf + len`). Every place in `untracked_places` must
    /// satisfy [`stores_no_identity`] at transfer time (no tracked target, not
    /// unknown), while all dereferenced bases and intermediate links are
    /// checked via `value_bases` and `chains`.
    PointerExpr { untracked_places: Vec<String> },
}

/// The temporary a stored call result is bound to between the call and the
/// store. Never a C identifier (a leading double underscore is reserved), and
/// forgotten after the store.
pub const STORE_TEMPORARY: &str = "__qcore_sub_object_value__";

/// Why [`read_destination`] or [`read_value`] refused, for the census.
pub type Refusal = &'static str;

fn close_of(texts: &[&str], open: usize, left: &str, right: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        if *text == left {
            depth += 1;
        } else if *text == right {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

/// How a record-typed root is declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootKind {
    /// `T * name`, or a formal spelled `T name [ N ]` (C11 6.7.6.3p7): a
    /// pointer the store dereferences.
    Pointer,
    /// `T ** name`, or a formal spelled `T * name [ N ]`: a pointer to a
    /// record pointer, dereferenced via `(*pp)->f` (card
    /// **W45-SUB-OBJECT-STORE-PREFIX**).
    DoublePointer,
    /// `T name`: this function's own record object.
    Object,
    /// A local `T name [ N ]`: this function's own array of records.
    Array,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum RootEntry {
    Record {
        tag: String,
        kind: RootKind,
        const_pointee: bool,
    },
    VoidPointer,
    /// Card **W45-LOCAL-POINTER-ARRAY-STORE**: a non-formal, non-static,
    /// non-volatile, non-atomic local array of single-level pointers
    /// (`char *labels[N];`, `const char *labels[N];`).
    LocalPointerArray,
}

fn is_local_pointer_array_specifiers(specifiers: &[&str]) -> bool {
    !specifiers.is_empty()
        && !specifiers.iter().any(|text| {
            matches!(
                *text,
                "volatile"
                    | "__volatile"
                    | "__volatile__"
                    | "_Atomic"
                    | "typedef"
                    | "static"
                    | "extern"
                    | "_Thread_local"
                    | "__thread"
            )
        })
}

fn is_mutable_void_specifiers(specifiers: &[&str]) -> bool {
    if specifiers.iter().any(|text| {
        matches!(
            *text,
            "const"
                | "volatile"
                | "__volatile"
                | "__volatile__"
                | "_Atomic"
                | "typedef"
                | "static"
                | "extern"
                | "_Thread_local"
                | "__thread"
        )
    }) {
        return false;
    }
    let core = specifiers
        .iter()
        .copied()
        .filter(|text| {
            !matches!(
                *text,
                "register" | "auto" | "restrict" | "__restrict" | "__restrict__"
            )
        })
        .collect::<Vec<_>>();
    core.as_slice() == ["void"]
}

/// Card **W45-SUB-OBJECT-STORES** & **W45-SUB-OBJECT-STORE-PREFIX**: the
/// record-typed and `void *` roots of one function — every name each of whose
/// declarations (formals and locals, read by the same total-or-reject
/// declarator reader as [`FunctionTypes::read`]) is `T name`, `T * name`,
/// `T ** name`, `T name [ N ]`, or unqualified non-`const` `void * name`, with
/// `T` resolving to one `struct` tag ([`TypedAccessModel::record_tag`], which
/// also reads a typedef that defines its own `struct TAG { … }`). Two
/// disagreeing declarations of one name make it unusable. Empty when the
/// reader refuses the function.
#[derive(Clone, Debug, Default)]
pub struct RecordRoots {
    roots: std::collections::BTreeMap<String, Option<RootEntry>>,
}

impl RecordRoots {
    pub fn read(
        model: &TypedAccessModel,
        parameters: &[&str],
        body: &[&str],
        formals: &std::collections::BTreeSet<String>,
    ) -> Self {
        let Some(facts) = crate::typed_field_access::declarator_facts(parameters, body) else {
            return Self::default();
        };
        let mut roots = std::collections::BTreeMap::new();
        for fact in facts {
            let specifiers = fact
                .specifiers
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            let formal = formals.contains(&fact.name);
            let kind = match (fact.stars, fact.dimensions) {
                (1, 0) => Some(RootKind::Pointer),
                (2, 0) => Some(RootKind::DoublePointer),
                (1, 1) if formal => Some(RootKind::DoublePointer),
                (0, 0) => Some(RootKind::Object),
                (0, 1) if formal => Some(RootKind::Pointer),
                (0, 1) => Some(RootKind::Array),
                _ => None,
            };
            let reading = if fact.stars == 1
                && fact.dimensions == 0
                && is_mutable_void_specifiers(&specifiers)
            {
                Some(RootEntry::VoidPointer)
            } else if !formal
                && fact.stars == 1
                && fact.dimensions == 1
                && is_local_pointer_array_specifiers(&specifiers)
            {
                Some(RootEntry::LocalPointerArray)
            } else if let Some((tag, target_const)) = model.record_pointer_typedef_tag(&specifiers)
            {
                // Card W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED: pointer typedef
                // (`typedef struct foo *foo_t;`, `typedef struct { … } *T_ptr;`,
                // or agreeing alias to one) carries one implicit pointer level.
                let ptr_kind = match (fact.stars, fact.dimensions) {
                    (0, 0) => Some(RootKind::Pointer),
                    (1, 0) => Some(RootKind::DoublePointer),
                    (0, 1) if formal => Some(RootKind::DoublePointer),
                    _ => None,
                };
                let const_pointee = specifiers.contains(&"const") || target_const;
                ptr_kind.map(|kind| RootEntry::Record {
                    tag,
                    kind,
                    const_pointee,
                })
            } else {
                let const_pointee = specifiers.contains(&"const");
                kind.and_then(|kind| {
                    let (tag, target_const) = model.record_tag_with_const(&specifiers)?;
                    Some(RootEntry::Record {
                        tag,
                        kind,
                        const_pointee: const_pointee || target_const,
                    })
                })
            };
            match roots.get(&fact.name) {
                Some(existing) if *existing != reading => {
                    roots.insert(fact.name, None);
                }
                Some(_) => {}
                None => {
                    roots.insert(fact.name, reading);
                }
            }
        }
        Self { roots }
    }

    fn entry(&self, name: &str) -> Option<&RootEntry> {
        self.roots.get(name)?.as_ref()
    }
}

fn strip_outer_parens<'a, 'b>(mut tokens: &'b [&'a str]) -> &'b [&'a str] {
    while tokens.len() >= 2
        && tokens[0] == "("
        && close_of(tokens, 0, "(", ")") == Some(tokens.len() - 1)
    {
        tokens = &tokens[1..tokens.len() - 1];
    }
    tokens
}

/// Card **W45-SUB-OBJECT-STORE-PREFIX**: parse a single non-`const`,
/// non-`volatile`, non-`_Atomic` pointer cast to a complete, unambiguous,
/// non-`union` `struct` tag (`struct T *`, `T_t *`, with optional top-level
/// pointer qualifiers after `*`). Refuses unions, incomplete/ambiguous
/// structs, double pointers, scalars, `void *`, and `const` pointees.
fn parse_struct_pointer_cast(group: &[&str], model: &TypedAccessModel) -> Option<String> {
    let mut star_pos = None;
    for (idx, token) in group.iter().enumerate() {
        if *token == "*" {
            if star_pos.is_some() {
                return None;
            }
            star_pos = Some(idx);
        }
    }
    let Some(star) = star_pos else {
        // Card W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED: a cast to a single-pointer
        // struct typedef (`(foo_t)p` / `(T_ptr)p`) carries its one `*` inside
        // the typedef. Refuse any `const`, `volatile`, `_Atomic`, storage class,
        // or parenthesized declarator, and require a complete non-union struct
        // with a non-`const` pointee.
        if group.is_empty()
            || group.iter().any(|token| {
                matches!(
                    *token,
                    "const"
                        | "volatile"
                        | "__volatile"
                        | "__volatile__"
                        | "_Atomic"
                        | "typedef"
                        | "static"
                        | "extern"
                        | "("
                        | ")"
                )
            })
        {
            return None;
        }
        let (tag, const_pointee) = model.record_pointer_typedef_tag(group)?;
        if const_pointee {
            return None;
        }
        return model.record_definition_is_complete(&tag).then_some(tag);
    };
    let before_star = &group[..star];
    let after_star = &group[star + 1..];
    if before_star.is_empty()
        || !after_star
            .iter()
            .all(|token| matches!(*token, "const" | "restrict" | "__restrict" | "__restrict__"))
        || before_star.iter().any(|token| {
            matches!(
                *token,
                "const"
                    | "volatile"
                    | "__volatile"
                    | "__volatile__"
                    | "_Atomic"
                    | "typedef"
                    | "static"
                    | "extern"
                    | "("
                    | ")"
            )
        })
    {
        return None;
    }
    let (tag, const_pointee) = model.record_tag_with_const(before_star)?;
    if const_pointee {
        return None;
    }
    model.record_definition_is_complete(&tag).then_some(tag)
}

struct ParsedRoot<'a> {
    name: &'a str,
    tag: String,
    kind: RootKind,
    address: bool,
    prefix: RootPrefix,
    at: usize,
}

fn parse_root<'a>(
    left: &[&'a str],
    model: &TypedAccessModel,
    roots: &RecordRoots,
) -> Result<ParsedRoot<'a>, Refusal> {
    let resolve_direct =
        |name: &'a str, address: bool, at: usize| -> Result<ParsedRoot<'a>, Refusal> {
            match roots.entry(name) {
                Some(RootEntry::Record { tag, kind, .. }) if *kind != RootKind::DoublePointer => {
                    Ok(ParsedRoot {
                        name,
                        tag: tag.clone(),
                        kind: *kind,
                        address,
                        prefix: RootPrefix::Direct,
                        at,
                    })
                }
                _ => Err("root-untyped"),
            }
        };

    if let Some(name) = left.first().copied().filter(|name| is_name(name)) {
        return resolve_direct(name, false, 1);
    }
    if left.first() != Some(&"(") {
        return Err("prefix");
    }
    let close = close_of(left, 0, "(", ")").ok_or("prefix")?;
    if close + 1 >= left.len() {
        return Err("prefix");
    }
    let inner = strip_outer_parens(&left[1..close]);
    match inner {
        [name] if is_name(name) => resolve_direct(name, false, close + 1),
        ["&", name] if is_name(name) => resolve_direct(name, true, close + 1),
        // Card W45-SUB-OBJECT-STORE-PREFIX: dereference root `(*pp)->f`
        // through a `T **` base whose pointee struct `T` is complete and
        // non-union.
        ["*", rest @ ..] => {
            let [name] = strip_outer_parens(rest) else {
                return Err("prefix");
            };
            if !is_name(name) {
                return Err("prefix");
            }
            match roots.entry(name) {
                Some(RootEntry::Record {
                    tag,
                    kind: RootKind::DoublePointer,
                    const_pointee: false,
                }) => {
                    if !model.record_definition_is_complete(tag) {
                        return Err("incomplete-record");
                    }
                    Ok(ParsedRoot {
                        name,
                        tag: tag.clone(),
                        kind: RootKind::Pointer,
                        address: false,
                        prefix: RootPrefix::Dereference,
                        at: close + 1,
                    })
                }
                Some(RootEntry::Record {
                    kind: RootKind::DoublePointer,
                    const_pointee: true,
                    ..
                }) => Err("cast-const"),
                _ => Err("root-untyped"),
            }
        }
        // Card W45-SUB-OBJECT-STORE-PREFIX: checked cast root `((T *)p)->f`
        // when `T` matches the declared struct type, or `p` is `void *` cast
        // to a complete non-union struct pointer `T *`.
        ["(", ..] => {
            let type_close = close_of(inner, 0, "(", ")").ok_or("prefix")?;
            if type_close + 1 >= inner.len() {
                return Err("prefix");
            }
            let cast_type = &inner[1..type_close];
            let [name] = strip_outer_parens(&inner[type_close + 1..]) else {
                return Err("prefix");
            };
            if !is_name(name) {
                return Err("prefix");
            }
            let cast_tag = parse_struct_pointer_cast(cast_type, model).ok_or("prefix")?;
            match roots.entry(name) {
                Some(RootEntry::Record {
                    tag,
                    kind: RootKind::Pointer,
                    const_pointee: false,
                }) if *tag == cast_tag => Ok(ParsedRoot {
                    name,
                    tag: cast_tag,
                    kind: RootKind::Pointer,
                    address: false,
                    prefix: RootPrefix::Direct,
                    at: close + 1,
                }),
                Some(RootEntry::VoidPointer) => Ok(ParsedRoot {
                    name,
                    tag: cast_tag,
                    kind: RootKind::Pointer,
                    address: false,
                    prefix: RootPrefix::VoidCast,
                    at: close + 1,
                }),
                Some(_) => Err("cast-mismatch"),
                None => Err("root-untyped"),
            }
        }
        _ => Err("prefix"),
    }
}

fn member_kind(model: &TypedAccessModel, tag: &str, field: &str) -> Option<MemberKind> {
    if model.scalar_field(tag, field) {
        Some(MemberKind::Scalar)
    } else if model.single_pointer_field(tag, field)
        || model.void_pointer_field(tag, field)
        || model.record_pointer_field(tag, field).is_some()
    {
        Some(MemberKind::Pointer)
    } else {
        // Card W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED: per-member
        // classification for single-definition non-union structs with
        // unreadable sibling members (function pointers, bitfields, inline
        // aggregates) and defining-typedef `enum` scalar members.
        match model.sub_object_store_member_class(tag, field) {
            SubObjectMemberClass::Scalar => Some(MemberKind::Scalar),
            SubObjectMemberClass::Pointer => Some(MemberKind::Pointer),
            SubObjectMemberClass::Unreadable => None,
        }
    }
}

/// Read one left-hand side as a store into one member — or, for a scalar leaf
/// (card **W45-SUB-OBJECT-STORE-CHAIN**), through a bounded member chain or
/// nested aggregate — through a resolved, typed base. `roots` is
/// [`RecordRoots::read`]'s answer for the function.
pub fn read_destination(
    left: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    roots: &RecordRoots,
) -> Result<Destination, Refusal> {
    if !types.is_readable() {
        return Err("declarations-unreadable");
    }
    // Card W45-LOCAL-POINTER-ARRAY-STORE: `A [ I ]` or `( A ) [ I ]` where `A`
    // is a function-local array of single-level pointers (`char *labels[N]`).
    if let Some((arr_name, sub_open)) = match left {
        [name, "[", ..] if is_name(name) => Some((*name, 1)),
        ["(", name, ")", "[", ..] if is_name(name) => Some((*name, 3)),
        _ => None,
    } && matches!(roots.entry(arr_name), Some(RootEntry::LocalPointerArray))
        && close_of(left, sub_open, "[", "]") == Some(left.len() - 1)
    {
        let index = &left[sub_open + 1..left.len() - 1];
        if !is_scalar_value_expression(index, model, types) {
            return Err("subscript-index");
        }
        return Ok(Destination {
            base: None,
            place: format!("{arr_name}[]"),
            member: MemberKind::Pointer,
            links: Vec::new(),
            prefix: RootPrefix::Direct,
            local_array: true,
        });
    }
    // The root: `N`, `( N )`, `( & N )`, `(( T * ) p )`, or `( * pp )`.
    let parsed = parse_root(left, model, roots)?;
    let root = parsed.name;
    let root_tag = &parsed.tag;
    let kind = &parsed.kind;
    let address = parsed.address;
    let prefix = parsed.prefix;
    let mut at = parsed.at;
    let pointer = *kind == RootKind::Pointer;
    let array = *kind == RootKind::Array;
    if address && !matches!(kind, RootKind::Object) {
        return Err("address-of-pointer");
    }
    // An optional subscript through a record pointer, or into a local array.
    let mut subscripted = false;
    if left.get(at) == Some(&"[") {
        if !(pointer || array) || address {
            return Err("subscript-of-object");
        }
        let close = close_of(left, at, "[", "]").ok_or("subscript")?;
        let index = &left[at + 1..close];
        if !is_scalar_value_expression(index, model, types) {
            return Err("subscript-index");
        }
        subscripted = true;
        at = close + 1;
    }
    // First selection: `->` through a pointer (or `( & S )`), `.` on an
    // object or an element.
    let arrow = left.get(at..at + 2) == Some(&["-", ">"][..]);
    let (first_field, first_len) = if arrow {
        (left.get(at + 2).copied(), 3)
    } else if left.get(at) == Some(&".") {
        (left.get(at + 1).copied(), 2)
    } else {
        return Err("selection");
    };
    let first_field = first_field
        .filter(|field| is_name(field))
        .ok_or("selection")?;
    let through_pointer = match (kind, address, subscripted, arrow) {
        // `R -> F`, `R [ I ] . F`
        (RootKind::Pointer, false, false, true) | (RootKind::Pointer, false, true, false) => true,
        // `S . F`, `( & S ) -> F`, a local `A [ I ] . F`
        (RootKind::Object, false, false, false)
        | (RootKind::Object, true, false, true)
        | (RootKind::Array, false, true, false) => false,
        _ => return Err("selector-mismatch"),
    };
    at += first_len;

    let place_root = if prefix == RootPrefix::Dereference {
        format!("*{root}")
    } else {
        root.to_owned()
    };

    // Single member selection (W45-SUB-OBJECT-STORES & W45-SUB-OBJECT-STORE-PREFIX):
    // admits both scalar and pointer members with exact place spelling.
    if at == left.len() {
        let member = member_kind(model, root_tag, first_field).ok_or("member")?;
        let place = if subscripted {
            format!("{place_root}[].{first_field}")
        } else if through_pointer {
            format!("{place_root}->{first_field}")
        } else {
            format!("{place_root}.{first_field}")
        };
        return Ok(Destination {
            base: through_pointer.then(|| root.to_owned()),
            place,
            member,
            links: Vec::new(),
            prefix,
            local_array: false,
        });
    }

    // Card W45-SUB-OBJECT-STORE-CHAIN: bounded member chain / nested aggregate
    // / subscripted array-of-struct destination ending in a non-volatile,
    // non-atomic scalar leaf.
    let mut tag = root_tag.clone();
    let mut field = first_field;
    let mut selections = if subscripted { 2usize } else { 1usize };
    let mut links: Vec<String> = Vec::new();
    let mut segment = if subscripted {
        format!("[].{first_field}")
    } else {
        first_field.to_owned()
    };
    let mut place = if subscripted {
        format!("{place_root}[].{first_field}")
    } else if through_pointer {
        format!("{place_root}->{first_field}")
    } else {
        format!("{place_root}.{first_field}")
    };

    loop {
        if !model.record_definition_is_complete(&tag) {
            return Err("incomplete-record");
        }
        let next_arrow = left.get(at..at + 2) == Some(&["-", ">"][..]);
        let next_dot = left.get(at) == Some(&".");
        if next_arrow {
            let pointee = model.record_pointer_field(&tag, field).ok_or("chain")?;
            if selections >= crate::indirect_chain_access::CHAIN_SELECTION_LIMIT {
                return Err("depth-limit");
            }
            links.push(std::mem::take(&mut segment));
            tag = pointee.to_owned();
            at += 2;
            field = left
                .get(at)
                .copied()
                .filter(|name| is_name(name))
                .ok_or("selection")?;
            at += 1;
            selections += 1;
            segment.push_str(field);
            place.push_str("->");
            place.push_str(field);
        } else if next_dot {
            let embedded = model.record_field(&tag, field).ok_or("chain")?;
            if selections >= crate::indirect_chain_access::CHAIN_SELECTION_LIMIT {
                return Err("depth-limit");
            }
            tag = embedded.to_owned();
            at += 1;
            field = left
                .get(at)
                .copied()
                .filter(|name| is_name(name))
                .ok_or("selection")?;
            at += 1;
            selections += 1;
            if !segment.is_empty() {
                segment.push('.');
            }
            segment.push_str(field);
            place.push('.');
            place.push_str(field);
        } else if left.get(at) == Some(&"[") {
            let close = close_of(left, at, "[", "]").ok_or("subscript")?;
            let index = &left[at + 1..close];
            if !is_scalar_value_expression(index, model, types) {
                return Err("subscript-index");
            }
            selections += 1;
            if selections > crate::indirect_chain_access::CHAIN_SELECTION_LIMIT {
                return Err("depth-limit");
            }
            let after_sub = close + 1;
            if after_sub == left.len() {
                if model.scalar_array_field(&tag, field) {
                    if prefix != RootPrefix::Direct && !links.is_empty() {
                        return Err("chain");
                    }
                    place.push_str("[]");
                    return Ok(Destination {
                        base: through_pointer.then(|| root.to_owned()),
                        place,
                        member: MemberKind::Scalar,
                        links,
                        prefix,
                        local_array: false,
                    });
                }
                return Err("chain");
            }
            let after_dot = left.get(after_sub) == Some(&".");
            let after_arrow = left.get(after_sub..after_sub + 2) == Some(&["-", ">"][..]);
            if after_dot && let Some(embedded) = model.record_array_field(&tag, field) {
                if selections >= crate::indirect_chain_access::CHAIN_SELECTION_LIMIT {
                    return Err("depth-limit");
                }
                segment.push_str("[]");
                place.push_str("[]");
                tag = embedded.to_owned();
                at = after_sub + 1;
                field = left
                    .get(at)
                    .copied()
                    .filter(|name| is_name(name))
                    .ok_or("selection")?;
                at += 1;
                selections += 1;
                segment.push('.');
                segment.push_str(field);
                place.push('.');
                place.push_str(field);
            } else if after_dot && let Some(pointee) = model.record_pointer_field(&tag, field) {
                if selections >= crate::indirect_chain_access::CHAIN_SELECTION_LIMIT {
                    return Err("depth-limit");
                }
                links.push(std::mem::take(&mut segment));
                place.push_str("[]");
                tag = pointee.to_owned();
                at = after_sub + 1;
                field = left
                    .get(at)
                    .copied()
                    .filter(|name| is_name(name))
                    .ok_or("selection")?;
                at += 1;
                selections += 1;
                segment.push_str(field);
                place.push('.');
                place.push_str(field);
            } else if after_arrow
                && let Some(pointee) = model.record_pointer_array_field(&tag, field)
            {
                if selections >= crate::indirect_chain_access::CHAIN_SELECTION_LIMIT {
                    return Err("depth-limit");
                }
                segment.push_str("[]");
                links.push(std::mem::take(&mut segment));
                place.push_str("[]");
                tag = pointee.to_owned();
                at = after_sub + 2;
                field = left
                    .get(at)
                    .copied()
                    .filter(|name| is_name(name))
                    .ok_or("selection")?;
                at += 1;
                selections += 1;
                segment.push_str(field);
                place.push_str("->");
                place.push_str(field);
            } else {
                return Err("chain");
            }
        } else {
            return Err("chain");
        }

        if at == left.len() {
            if !model.scalar_field(&tag, field)
                && model.sub_object_store_member_class(&tag, field) != SubObjectMemberClass::Scalar
            {
                return Err("chain");
            }
            if prefix != RootPrefix::Direct && !links.is_empty() {
                return Err("chain");
            }
            return Ok(Destination {
                base: through_pointer.then(|| root.to_owned()),
                place,
                member: MemberKind::Scalar,
                links,
                prefix,
                local_array: false,
            });
        }
    }
}

/// Whether `right` is the null constant: `0`, `NULL`, or `( void * ) 0` with
/// any number of enclosing parentheses.
fn is_null_constant(mut right: &[&str]) -> bool {
    while right.len() >= 2
        && right[0] == "("
        && close_of(right, 0, "(", ")") == Some(right.len() - 1)
    {
        right = &right[1..right.len() - 1];
    }
    matches!(right, ["0"] | ["NULL"] | ["(", "void", "*", ")", "0"])
}

/// Strip leading non-`volatile`, non-`_Atomic` pointer casts `( T * qual* )`
/// whose type carries no parenthesis, and enclosing parentheses.
fn strip_pointer_cast<'a, 'b>(mut right: &'b [&'a str]) -> &'b [&'a str] {
    loop {
        if right.len() >= 2
            && right[0] == "("
            && close_of(right, 0, "(", ")") == Some(right.len() - 1)
        {
            right = &right[1..right.len() - 1];
            continue;
        }
        if right.first() == Some(&"(")
            && let Some(close) = close_of(right, 0, "(", ")")
            && close + 1 < right.len()
            && crate::cast_semantics::is_qualified_pointer_cast_group(&right[1..close])
        {
            right = &right[close + 1..];
            continue;
        }
        return right;
    }
}

/// Strip leading non-`volatile`, non-`_Atomic` scalar casts `( T )` whose
/// type resolves to a scalar type name in `model`. Outer parentheses around
/// the whole call are not stripped so the returned slice remains a suffix of
/// the statement tokens.
fn strip_scalar_cast<'a, 'b>(
    mut right: &'b [&'a str],
    model: &TypedAccessModel,
) -> &'b [&'a str] {
    loop {
        if right.first() == Some(&"(")
            && let Some(close) = close_of(right, 0, "(", ")")
            && close + 1 < right.len()
            && model.scalar_type_name(&right[1..close])
        {
            right = &right[close + 1..];
            continue;
        }
        return right;
    }
}

/// Read the value of one store into a member of kind `member`.
///
/// `ValueSyntax::Call` is returned when `right` is one whole call after an
/// optional pointer cast (for a pointer member) or an optional leading scalar
/// cast (for a scalar member, card **W44-CALL-RESULT-INDIRECT-DESTINATION**);
/// the caller classifies that call itself.
pub fn read_value(
    right: &[&str],
    member: MemberKind,
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Result<ValueSyntax, Refusal> {
    if right.is_empty() {
        return Err("value-empty");
    }
    match member {
        MemberKind::Scalar => {
            if is_scalar_value_expression(right, model, types) {
                return Ok(ValueSyntax::Scalar(Vec::new()));
            }
            if let Some(plan) = typed_scalar_value(right, model, types) {
                return Ok(ValueSyntax::Scalar(plan.bases));
            }
            let core = strip_scalar_cast(right, model);
            if let [callee, "(", .., ")"] = core
                && is_name(callee)
                && close_of(core, 1, "(", ")") == Some(core.len() - 1)
            {
                return Ok(ValueSyntax::Call(core.len()));
            }
            Err("value-not-scalar")
        }
        MemberKind::Pointer => {
            if is_null_constant(right) {
                return Ok(ValueSyntax::Untracked);
            }
            let core = strip_pointer_cast(right);
            match core {
                ["__qcore_literal__"] => Ok(ValueSyntax::Untracked),
                [name] if is_name(name) => {
                    if types.declared_type(name).is_none() {
                        return Err("value-undeclared");
                    }
                    if types.declared_is_scalar(name) {
                        return Err("value-scalar-into-pointer");
                    }
                    Ok(ValueSyntax::Name((*name).to_owned()))
                }
                [callee, "(", .., ")"]
                    if is_name(callee) && close_of(core, 1, "(", ")") == Some(core.len() - 1) =>
                {
                    Ok(ValueSyntax::Call(core.len()))
                }
                _ => Err("value-shape"),
            }
        }
    }
}

/// Card **W45-LOCAL-POINTER-ARRAY-STORE**: read a non-owning pointer RHS for a
/// store into a function-local pointer array (`labels[i] = ...`):
/// - a single-selection pointer or scalar-array member read (`ctx->owner`,
///   `ctx->stage`, `s.name`), or a W44 multi-hop chain ending in a pointer or
///   scalar-array member (`ins->pu->name`), returning its dereferenced root in
///   `bases` and any intermediate link obligations in `chains`;
/// - a conditional expression (`cond ? "a" : cond2 ? "b" : "c"`) whose every
///   leaf is a string literal or NULL and whose every condition is a pure
///   scalar expression (attaching W43/W44 bases and chains for each condition).
pub(crate) fn read_local_pointer_array_rhs(
    right: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    roots: &RecordRoots,
    typed_bases: &super::UntrackedBases,
) -> Option<(Vec<String>, Vec<crate::indirect_chain_access::AccessChain>)> {
    let core = strip_pointer_cast(right);
    if core.is_empty() {
        return None;
    }
    // Form 1: ternary of string literals / NULL.
    if let Some((bases, chains)) =
        read_literal_ternary_rhs(core, model, types, typed_bases)
    {
        return Some((bases, chains));
    }
    // Form 2: single-selection pointer or scalar-array member read (`ctx->owner`, `ctx->stage`).
    if let Ok(dest) = read_destination(core, model, types, roots)
        && !dest.local_array
        && dest.prefix == RootPrefix::Direct
        && dest.links.is_empty()
        && dest.member == MemberKind::Pointer
    {
        let bases = dest.base.into_iter().collect();
        return Some((bases, Vec::new()));
    }
    if let Some(bases) = read_single_scalar_array_member(core, model, roots) {
        return Some((bases, Vec::new()));
    }
    // Form 3: multi-hop chain (`ins->pu->name`) ending in a pointer or scalar-array field.
    if let Ok(parsed) = crate::indirect_chain_access::parse_chain(core, 0, model, types)
        && parsed.end == core.len()
        && matches!(
            parsed.member_kind,
            crate::indirect_chain_access::MemberKind::Pointer
                | crate::indirect_chain_access::MemberKind::Array
        )
    {
        let mut bases = Vec::new();
        if parsed.dereferenced_root {
            bases.push(parsed.root.clone());
        }
        let chain = crate::indirect_chain_access::AccessChain {
            root_never_bound: typed_bases.never_bound(&parsed.root),
            root_bound_untracked: false,
            root_untracked_only: false,
            root: parsed.root,
            dereferenced_root: parsed.dereferenced_root,
            links: parsed.links,
            member: parsed.member,
        };
        return Some((bases, vec![chain]));
    }
    None
}

fn read_single_scalar_array_member(
    core: &[&str],
    model: &TypedAccessModel,
    roots: &RecordRoots,
) -> Option<Vec<String>> {
    let (root, through_pointer, field) = match core {
        [r, "-", ">", f] if is_name(r) && is_name(f) => (*r, true, *f),
        [r, ".", f] if is_name(r) && is_name(f) => (*r, false, *f),
        _ => return None,
    };
    let Some(RootEntry::Record { tag, kind, .. }) = roots.entry(root) else {
        return None;
    };
    let kind_ok = if through_pointer {
        *kind == RootKind::Pointer
    } else {
        *kind == RootKind::Object
    };
    if !kind_ok || !model.scalar_array_field(tag, field) {
        return None;
    }
    Some(if through_pointer {
        vec![root.to_owned()]
    } else {
        Vec::new()
    })
}

fn read_literal_ternary_rhs(
    tokens: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    typed_bases: &super::UntrackedBases,
) -> Option<(Vec<String>, Vec<crate::indirect_chain_access::AccessChain>)> {
    let tokens = strip_outer_parens(tokens);
    let (q_idx, c_idx) = split_top_level_ternary(tokens)?;
    let cond = &tokens[..q_idx];
    let then_arm = &tokens[q_idx + 1..c_idx];
    let else_arm = &tokens[c_idx + 1..];
    if cond.is_empty() || then_arm.is_empty() || else_arm.is_empty() {
        return None;
    }
    let mut bases = Vec::new();
    let mut chains = Vec::new();
    if !is_scalar_value_expression(cond, model, types) {
        let extension = |t: &[&str], i: usize| {
            crate::indirect_chain_access::scalar_chain_end(t, i, model, types)
        };
        let plan =
            crate::typed_field_access::typed_scalar_value_with(cond, model, types, &extension)?;
        let cond_chains =
            crate::indirect_chain_access::scalar_chains(cond, model, types, typed_bases);
        for b in plan.bases {
            if !bases.contains(&b) {
                bases.push(b);
            }
        }
        for ch in &cond_chains {
            if ch.dereferenced_root && !bases.contains(&ch.root) {
                bases.push(ch.root.clone());
            }
        }
        chains.extend(cond_chains);
    }
    for arm in [then_arm, else_arm] {
        let arm_core = strip_pointer_cast(arm);
        if is_null_constant(arm_core) || arm_core == ["__qcore_literal__"] {
            continue;
        }
        let (arm_bases, arm_chains) =
            read_literal_ternary_rhs(arm_core, model, types, typed_bases)?;
        for b in arm_bases {
            if !bases.contains(&b) {
                bases.push(b);
            }
        }
        chains.extend(arm_chains);
    }
    Some((bases, chains))
}

fn split_top_level_ternary(tokens: &[&str]) -> Option<(usize, usize)> {
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut q_idx = None;
    let mut ternary_depth = 0usize;
    for (i, &t) in tokens.iter().enumerate() {
        match t {
            "(" => paren += 1,
            ")" => paren = paren.checked_sub(1)?,
            "[" => bracket += 1,
            "]" => bracket = bracket.checked_sub(1)?,
            "?" if paren == 0 && bracket == 0 => {
                if q_idx.is_none() {
                    q_idx = Some(i);
                } else {
                    ternary_depth += 1;
                }
            }
            ":" if paren == 0 && bracket == 0 && q_idx.is_some() => {
                if ternary_depth == 0 {
                    return Some((q_idx?, i));
                }
                ternary_depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/// Card **W45-SUB-OBJECT-STORE-VALUE-SHAPES**: syntactic reading of a
/// non-owning pointer-member read (`y->g`, `s.g`, `y->a->g`) or pointer +
/// scalar offset arithmetic (`w->op + len`, `buf + len`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PointerValueShape {
    /// Bases dereferenced by the RHS (pointer-member roots and any scalar
    /// offset dereferences), checked via W43 `indirect_scalar_base_resolves`.
    pub bases: Vec<String>,
    /// Places whose bindings must satisfy [`stores_no_identity`] at transfer
    /// time (no tracked target, not unknown).
    pub untracked_places: Vec<String>,
    /// W44 intermediate link obligations (for multi-hop pointer-member reads
    /// or multi-hop scalar offsets).
    pub chains: Vec<crate::indirect_chain_access::AccessChain>,
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

fn is_value_ending_token(token: &str) -> bool {
    is_name(token)
        || token == ")"
        || token == "]"
        || token.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

/// Split `tokens` at the rightmost top-level binary `+` or `-`, skipping
/// `->`, `++`, `--`, and unary `+`/`-`.
fn split_trailing_additive<'a, 'b>(
    tokens: &'b [&'a str],
) -> Option<(&'b [&'a str], &'b [&'a str])> {
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut split = None;
    for (index, &token) in tokens.iter().enumerate() {
        match token {
            "(" => paren += 1,
            ")" => paren = paren.checked_sub(1)?,
            "[" => bracket += 1,
            "]" => bracket = bracket.checked_sub(1)?,
            "+" | "-" if paren == 0 && bracket == 0 && index > 0 && index + 1 < tokens.len() => {
                if token == "-" && tokens.get(index + 1) == Some(&">") {
                    continue;
                }
                if (token == "+"
                    && (tokens.get(index + 1) == Some(&"+") || tokens.get(index - 1) == Some(&"+")))
                    || (token == "-"
                        && (tokens.get(index + 1) == Some(&"-")
                            || tokens.get(index - 1) == Some(&"-")))
                {
                    continue;
                }
                if is_value_ending_token(tokens[index - 1]) {
                    split = Some(index);
                }
            }
            _ => {}
        }
    }
    let at = split?;
    Some((&tokens[..at], &tokens[at + 1..]))
}

fn read_pure_scalar_offset(
    offset: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    typed_bases: &super::UntrackedBases,
    bases: &mut Vec<String>,
    chains: &mut Vec<crate::indirect_chain_access::AccessChain>,
) -> bool {
    if offset.is_empty() {
        return false;
    }
    if is_scalar_value_expression(offset, model, types) {
        return true;
    }
    let extension =
        |t: &[&str], i: usize| crate::indirect_chain_access::scalar_chain_end(t, i, model, types);
    let Some(plan) =
        crate::typed_field_access::typed_scalar_value_with(offset, model, types, &extension)
    else {
        return false;
    };
    let offset_chains =
        crate::indirect_chain_access::scalar_chains(offset, model, types, typed_bases);
    for b in plan.bases {
        push_unique(bases, b);
    }
    for ch in &offset_chains {
        if ch.dereferenced_root {
            push_unique(bases, ch.root.clone());
        }
    }
    chains.extend(offset_chains);
    true
}

/// Card **W45-SUB-OBJECT-STORE-VALUE-SHAPES**: read a non-owning
/// pointer-member RHS (`y->g`, `s.g`, `y->a->g`) or pointer + scalar offset
/// arithmetic (`w->op + len`, `buf + len`) for a store into a pointer member.
///
/// Formal pointer bases (`buf + len` where `buf` is a formal), local stack
/// arrays (`local_buf + len`), local struct array members (`local.buf`),
/// address-of expressions (`&local`), and non-scalar offsets all refuse
/// fail-closed (`None`). Tracked/owned bases, freed bases, and unknown
/// bindings are enforced at transfer time via `bases` and `untracked_places`.
pub(crate) fn read_pointer_value_shape(
    right: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    roots: &RecordRoots,
    typed_bases: &super::UntrackedBases,
    formals: &std::collections::BTreeSet<String>,
) -> Option<PointerValueShape> {
    if !types.is_readable() {
        return None;
    }
    let mut cur = strip_pointer_cast(right);
    if cur.is_empty() {
        return None;
    }
    let mut bases = Vec::new();
    let mut untracked_places = Vec::new();
    let mut chains = Vec::new();
    let mut saw_offset = false;
    // Peel up to 8 left-associative trailing `+ scalar` / `- scalar` offsets.
    for _ in 0..8 {
        let Some((lhs, offset)) = split_trailing_additive(cur) else {
            break;
        };
        if !read_pure_scalar_offset(offset, model, types, typed_bases, &mut bases, &mut chains) {
            return None;
        }
        saw_offset = true;
        cur = strip_pointer_cast(lhs);
        if cur.is_empty() {
            return None;
        }
    }

    // Form (a) / (b1): single-selection pointer-member read (`y->g`, `y[i].g`,
    // `s.g`, `(&s)->g`, `a[i].g`).
    if let Ok(dest) = read_destination(cur, model, types, roots)
        && !dest.local_array
        && dest.prefix == RootPrefix::Direct
        && dest.links.is_empty()
        && dest.member == MemberKind::Pointer
    {
        if let Some(base) = dest.base {
            push_unique(&mut bases, base.clone());
            push_unique(&mut untracked_places, base);
        }
        push_unique(&mut untracked_places, dest.place);
        return Some(PointerValueShape {
            bases,
            untracked_places,
            chains,
        });
    }

    // Pointer-dereferenced scalar-array member (`w->buf` or `(w)->buf` where
    // `w` is a pointer root, never a local stack struct object).
    let deref_array_root = match cur {
        [r, "-", ">", f] if is_name(r) && is_name(f) => Some((*r, *f)),
        ["(", r, ")", "-", ">", f] if is_name(r) && is_name(f) => Some((*r, *f)),
        _ => None,
    };
    if let Some((root, field)) = deref_array_root
        && let Some(RootEntry::Record {
            tag,
            kind: RootKind::Pointer,
            ..
        }) = roots.entry(root)
        && model.scalar_array_field(tag, field)
    {
        push_unique(&mut bases, root.to_owned());
        push_unique(&mut untracked_places, root.to_owned());
        return Some(PointerValueShape {
            bases,
            untracked_places,
            chains,
        });
    }

    // Multi-hop chain ending in a pointer member (or a dereferenced-root
    // scalar-array member, never a local stack struct's array).
    if let Ok(parsed) = crate::indirect_chain_access::parse_chain(cur, 0, model, types)
        && parsed.end == cur.len()
        && (parsed.member_kind == crate::indirect_chain_access::MemberKind::Pointer
            || (parsed.member_kind == crate::indirect_chain_access::MemberKind::Array
                && parsed.dereferenced_root))
    {
        if parsed.dereferenced_root {
            push_unique(&mut bases, parsed.root.clone());
            push_unique(&mut untracked_places, parsed.root.clone());
        }
        let chain = crate::indirect_chain_access::AccessChain {
            root_never_bound: typed_bases.never_bound(&parsed.root),
            root_bound_untracked: false,
            root_untracked_only: false,
            root: parsed.root,
            dereferenced_root: parsed.dereferenced_root,
            links: parsed.links,
            member: parsed.member,
        };
        chains.push(chain);
        return Some(PointerValueShape {
            bases,
            untracked_places,
            chains,
        });
    }

    // Form (b2): bare non-formal, non-array pointer variable + scalar offset
    // (`buf + len`, `(char *)buf + n`).
    if saw_offset
        && let [name] = cur
        && is_name(name)
        && types.declared_type(name).is_some()
        && !types.declared_is_scalar(name)
        && types.scalar_element(name) != Some(crate::typed_field_access::ScalarElement::Array)
        && types.record_array_element(name).is_none()
        && !matches!(
            roots.entry(name),
            Some(
                RootEntry::Record {
                    kind: RootKind::Object | RootKind::Array,
                    ..
                } | RootEntry::LocalPointerArray
            )
        )
        && !formals.contains(*name)
    {
        push_unique(&mut untracked_places, (*name).to_owned());
        return Some(PointerValueShape {
            bases,
            untracked_places,
            chains,
        });
    }

    None
}

/// The syntactic reading of a value, before the classifier decides a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueSyntax {
    Scalar(Vec<String>),
    Untracked,
    Name(String),
    /// One whole call: the number of trailing tokens of the right-hand side
    /// that spell it (after any cast).
    Call(usize),
    /// Card **W45-SUB-OBJECT-STORE-VALUE-SHAPES**: a non-owning pointer-member
    /// read or pointer + scalar offset arithmetic.
    PointerExpr {
        bases: Vec<String>,
        untracked_places: Vec<String>,
    },
}

/// The flow decision of one admitted sub-object store: the `SubObjectStore`
/// arm of [`super::transfer`]. `base` is the ordinary transfer, used for the
/// fallback refusal and for a stored call.
pub(super) fn transfer(
    function: &str,
    node: &super::LegacyCfgNode,
    state: super::AbstractState,
    context: &super::TransferContext<'_>,
    alias: &super::NodeAliasFacts,
    diagnostics: &mut std::collections::BTreeSet<super::LegacyDiagnostic>,
    base: &dyn Fn(
        &super::LegacyCfgNode,
        super::AbstractState,
        &mut std::collections::BTreeSet<super::LegacyDiagnostic>,
    ) -> super::AbstractState,
) -> super::AbstractState {
    let super::LegacyInstruction::SubObjectStore {
        destination,
        value,
        value_bases,
        alias_read,
        fallback,
        chains,
    } = &node.instruction
    else {
        return base(node, state, diagnostics);
    };
    let refuse =
        |state: super::AbstractState,
         diagnostics: &mut std::collections::BTreeSet<super::LegacyDiagnostic>| {
            base(&super::with_instruction(node, fallback), state, diagnostics)
        };
    if let Some(read) = alias_read {
        super::require_unaliased_reads(
            function,
            node.line,
            std::slice::from_ref(read),
            &state,
            &context.not_new,
            alias,
            diagnostics,
        );
    }
    // 1. The dereferenced base, every base the scalar value reads through, and
    //    every W44-INDIRECT-CHAIN-ACCESS link obligation (card
    //    W45-SUB-OBJECT-STORE-CHAIN).
    let sanctioned = destination.base.as_ref().is_some_and(|pointer_base| {
        context
            .sanctioned
            .contains(format!("*{pointer_base}").as_str())
    });
    if sanctioned || !bases_resolve(destination, value_bases, &state) {
        return refuse(state, diagnostics);
    }
    for chain in chains {
        if super::null_premise_route::chain_resolves_premised(function, node.line, &state, chain)
            .is_err()
        {
            return refuse(state, diagnostics);
        }
    }
    // 2. and 3. The value.
    let mut state = state;
    match value {
        StoredValue::Scalar { .. } | StoredValue::Untracked => {}
        StoredValue::Name(name) => {
            if !stores_no_identity(&state, name) {
                return refuse(state, diagnostics);
            }
        }
        StoredValue::Call(call) => {
            state = base(&super::with_instruction(node, call), state, diagnostics);
            if !stores_no_identity(&state, STORE_TEMPORARY) {
                // The call's result reached a store this rule refuses. The
                // refused hand-on rule reads the statement's own tokens, which
                // never spell the temporary, so its identities are marked here:
                // they may have been stored.
                if let Some(pointer) = state.pointers.remove(STORE_TEMPORARY) {
                    super::mark_unresolved_effect(&mut state, &pointer);
                }
                return refuse(state, diagnostics);
            }
            state.pointers.remove(STORE_TEMPORARY);
        }
        StoredValue::PointerExpr { untracked_places } => {
            if !untracked_places
                .iter()
                .all(|place| stores_no_identity(&state, place))
            {
                return refuse(state, diagnostics);
            }
        }
    }
    // The member's old fact no longer describes it.
    state.pointers.remove(&destination.place);
    // Card RECORD-VALUE-NULL-MEMBER-DEREF: record when a pointer member
    // (e.g. `p->q = 0`) may be NULL on a reaching path so subsequent
    // intermediate-link dereferences (`p->q->n`) refuse fail-closed, and clear
    // the place on a non-null overwrite.
    state.null_member_places.remove(&destination.place);
    if destination.member == MemberKind::Pointer {
        let may_be_null = match value {
            StoredValue::Untracked | StoredValue::Call(_) | StoredValue::PointerExpr { .. } => true,
            StoredValue::Name(name) => state
                .pointers
                .get(name)
                .is_none_or(|pointer| pointer.may_be_null),
            StoredValue::Scalar { .. } => false,
        };
        if may_be_null {
            state.null_member_places.insert(destination.place.clone());
        }
    }
    state
}

/// Step 1: the dereferenced base resolves as W43's obligation requires, a
/// pointer member's base carries no tracked target, a `void *` cast root
/// (`RootPrefix::VoidCast`) carries no tracked target, a dereference root
/// (`RootPrefix::Dereference`) also resolves its dereferenced slot `*pp`, and
/// every base a scalar value reads through resolves.
fn bases_resolve(
    destination: &Destination,
    value_bases: &[String],
    state: &super::AbstractState,
) -> bool {
    let dest_ok = destination.base.as_ref().is_none_or(|pointer_base| {
        if super::base_is_const_dropped(state, pointer_base)
            || !super::indirect_scalar_base_resolves(state, pointer_base)
        {
            return false;
        }
        let tracked_base = state
            .pointers
            .get(pointer_base)
            .is_some_and(|pointer| !pointer.targets.is_empty());
        if destination.member == MemberKind::Pointer && tracked_base {
            return false;
        }
        match destination.prefix {
            RootPrefix::Direct => true,
            RootPrefix::VoidCast => !tracked_base,
            RootPrefix::Dereference => {
                let inner_slot = format!("*{pointer_base}");
                if super::base_is_const_dropped(state, &inner_slot)
                    || !super::indirect_scalar_base_resolves(state, &inner_slot)
                {
                    return false;
                }
                !(destination.member == MemberKind::Pointer
                    && state
                        .pointers
                        .get(&inner_slot)
                        .is_some_and(|pointer| !pointer.targets.is_empty()))
            }
        }
    });
    dest_ok
        && value_bases.iter().all(|read| {
            !super::base_is_const_dropped(state, read)
                && super::indirect_scalar_base_resolves(state, read)
        })
}

/// Whether [`transfer`] applies a stored call's effects at this state: its
/// base premises (step 1) hold. The settled-state passes then examine that
/// call exactly as they examine any other, so every borrowed actual keeps its
/// liveness precondition. The out-slot sanction is not visible here; a base
/// it covers is examined too, which can only report more.
pub(super) fn call_runs(
    instruction: &super::LegacyInstruction,
    state: &super::AbstractState,
) -> bool {
    let super::LegacyInstruction::SubObjectStore {
        destination,
        value_bases,
        chains,
        ..
    } = instruction
    else {
        return false;
    };
    bases_resolve(destination, value_bases, state)
        && chains
            .iter()
            .all(|chain| crate::indirect_chain_access::chain_resolves(state, chain).is_ok())
}

/// Step 3: whether storing the pointer `name` holds stores no identity this
/// function tracks — no binding on any reaching path, or a binding with no
/// target that is not unknown (a null or untracked value). Any target, and an
/// unknown binding that may denote any identity, is custody the store would
/// hand on unseen, so the store keeps its refusal.
fn stores_no_identity(state: &super::AbstractState, name: &str) -> bool {
    state
        .pointers
        .get(name)
        .is_none_or(|pointer| pointer.targets.is_empty() && !pointer.unknown)
}

#[cfg(test)]
#[path = "../tests/unit/legacy_sub_object_store.rs"]
mod tests;
