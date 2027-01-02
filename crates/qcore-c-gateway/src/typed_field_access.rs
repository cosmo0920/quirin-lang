//! Typed direct scalar-field access classification for the resource projection.
//!
//! The resource importer rejects any statement whose *tokens* contain `->`, a
//! non-numeric `.`, `[`, `]` or a unary `*`
//! ([`crate::legacy_c`]'s `contains_unmodeled_access`). That gate is lexical: it
//! carries no declared type, so it cannot separate a scalar field store from a
//! pointer store, a union write or an address escape. Everything it rejects
//! becomes `Unknown`, which poisons the enclosing function's resource state.
//!
//! This module supplies the missing *typed* premise from the C declarations of
//! the same preprocessed translation unit the importer is already reading, and
//! admits one conjunctive whitelist of accesses as resource-projection no-ops:
//!
//! 1. the statement contains no call and no braces (checked by the caller);
//! 2. it contains no `&`, `*`, `[` or `]` token at all, so no address-of, no
//!    dereference and no subscript can occur;
//! 3. every member access is exactly `base -> field` or `base . field` where
//!    `base` is a direct identifier naming a formal or local of the enclosing
//!    function whose *declared* type is, respectively, a single-star pointer to
//!    a complete record or that record itself;
//! 4. the record is a `struct`, is defined exactly once in the translation
//!    unit, and every one of its member declarations was read successfully;
//! 5. the accessed field's *declared* type is a non-pointer, non-array
//!    arithmetic or enumeration type carrying neither `volatile` nor `_Atomic`;
//! 6. the access does not continue (`a->b->c`, `a->b.c`, `a->b[i]`, `a->b(…)`
//!    all reject);
//! 7. every remaining identifier in the statement is an enumeration constant or
//!    a variable of the same function with a declared scalar type — which
//!    rejects casts, type names and every pointer-valued operand;
//! 8. the base is a name this function never binds to a resource identity: it
//!    is not a formal the projection protects, is never assigned, incremented
//!    or address-taken, and never appears in any call's argument list.
//!
//! Anything else keeps the existing lexical rejection and its existing
//! diagnostic. No library, record, field or function name appears in any rule
//! below: admission is decided only by declared C types and expression shape.
//!
//! **Soundness.** A read or write of a non-pointer arithmetic or enumeration
//! member of a non-union record can neither create, destroy, alias nor transfer
//! a tracked resource identity, so it is custody-neutral and the statement is a
//! no-op for this projection. Unions are excluded because a scalar store can
//! overwrite an overlapping pointer member; `volatile` and `_Atomic` because
//! they carry side effects the projection does not model; address-of because it
//! escapes a sub-object the projection cannot name.
//!
//! Custody neutrality alone would not be enough. A neutral read through a
//! pointer this function already released would turn a program the projection
//! cannot judge into a `Safe` one, which is exactly the fail-closed pin
//! `unmodeled_memory_reads_do_not_become_neutral_effects` protects. Premise 8
//! closes that: a base the projection never binds carries no released, escaped
//! or reallocated identity for this classification to erase. Whether the
//! *caller* released it is outside this analyzer's model at every other site
//! too, and is not claimed here.
//!
//! **Premises.** Two, both explicit. (a) The declarations read here are the ones
//! in force at the access — the reader refuses the whole function whenever it
//! meets a declaration it cannot read, so a declaration it did not understand
//! cannot silently shadow one it did. (b) The program respects C effective
//! types: storage declared as a record is not accessed through an incompatible
//! record type whose overlapping member is a pointer. Neither premise is proved
//! here.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::record_pointer_class::{PointedNames, Position, RecordTypes};

// ---------------------------------------------------------------------------
// Card BASE-TYPE-READER-CENSUS (wave 37): note sinks, and why they are shaped
// this way.
//
// The census must not become a **second** reader of declared types — that is
// the mistake card `C-GATEWAY-INDIRECT-CENSUS` made with source text and that
// `C-GATEWAY-INDIRECT-CENSUS-2` exists to avoid. So the cause of every
// `DeclaredType::Opaque` answer is recorded **by the reader, at the return that
// produces it**, and carried out to the census rather than re-derived.
//
// With the `indirect-census` feature off, `OpaqueNote` is `()`, `DeclCensus` is
// a unit struct, and each `note_*!` macro expands to a borrow of its sink with
// the cause tokens dropped before type checking — so no cause value is
// constructed, no map is allocated and no branch is taken. The reader below is
// one function either way.

#[cfg(feature = "indirect-census")]
pub(crate) type OpaqueNote = crate::indirect_census::OpaqueNote;
/// With the feature off the sink carries nothing. It is a newtype rather than
/// `()` so that `OpaqueNote::default()` is an ordinary value construction at
/// every call site under both configurations, and neither configuration needs a
/// lint exemption to say the same thing.
#[cfg(not(feature = "indirect-census"))]
#[derive(Clone, Debug, Default)]
pub(crate) struct OpaqueNote(());

#[cfg(feature = "indirect-census")]
pub(crate) type DeclCensus = crate::indirect_census::DeclCensus;
#[cfg(not(feature = "indirect-census"))]
#[derive(Clone, Debug, Default)]
pub(crate) struct DeclCensus(());

/// Record the specifier-level cause of one `Opaque` answer.
#[cfg(feature = "indirect-census")]
macro_rules! note_opaque {
    ($note:expr, $cause:expr) => {
        *$note = Some($cause)
    };
}
#[cfg(not(feature = "indirect-census"))]
macro_rules! note_opaque {
    ($note:expr, $cause:expr) => {
        let _ = &$note;
    };
}

/// Record the rule that refused a whole function's declarations. First writer
/// wins: the reader stops at its first refusal, so that is the rule to report.
#[cfg(feature = "indirect-census")]
macro_rules! note_refusal {
    ($census:expr, $cause:expr) => {
        if $census.refusal.is_none() {
            $census.refusal = Some($cause);
        }
    };
}
#[cfg(not(feature = "indirect-census"))]
macro_rules! note_refusal {
    ($census:expr, $cause:expr) => {
        let _ = &$census;
    };
}

/// Attach a specifier-level cause to the name it made `Opaque`.
#[cfg(feature = "indirect-census")]
macro_rules! note_name_opaque {
    ($census:expr, $name:expr, $note:expr) => {
        if let Some(cause) = $note.clone() {
            $census.opaque.insert($name.to_owned(), cause);
        }
    };
}
#[cfg(not(feature = "indirect-census"))]
macro_rules! note_name_opaque {
    ($census:expr, $name:expr, $note:expr) => {
        let _ = &$census;
    };
}

/// A declared C type, as far as this reader is willing to commit to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DeclaredType {
    /// Non-pointer, non-array arithmetic or enumeration type, without
    /// `volatile` or `_Atomic`.
    Scalar,
    /// The named record type itself, with no pointer or array modifier.
    Record(String),
    /// Exactly one `*` applied to the named record type.
    RecordPointer(String),
    /// Anything this reader will not commit to. Never admitted.
    Opaque,
}

#[derive(Clone, Debug, Default)]
struct RecordInfo {
    definitions: usize,
    /// `union` tags are recorded so that they can be refused, never admitted.
    union_tag: bool,
    /// Every member declaration of the single definition was read.
    complete: bool,
    scalar_fields: BTreeSet<String>,
    /// Card **W43-COLLECTION-LOOP-SHAPES**: unqualified non-array integer
    /// members with their integer class, for member-bound counted loops.
    integer_fields: BTreeMap<String, IntegerClass>,
    /// Members whose declared type is a scalar *or* a pointer of any depth,
    /// with no array modifier and no rejecting qualifier. Reading one of these
    /// yields a value, never an aggregate sub-object. Used only by the borrowed
    /// actual rule in [`crate::borrowed_actual`], never by the scalar no-op
    /// rule: a pointer member may not be *written* under this classification.
    borrowable_fields: BTreeSet<String>,
    /// Members declared *exactly* `struct TAG * name` — one star, a `struct`
    /// specifier, no array modifier and no rejecting qualifier — mapped to
    /// `TAG`. Only these members may be *continued through* by the bounded
    /// access chain of [`crate::borrowed_actual`]; every other member ends the
    /// chain or refuses it. A `union`, a typedef this reader will not resolve,
    /// a multi-star member and a record-valued member are all absent here by
    /// construction, so a chain can never cross one.
    record_pointer_fields: BTreeMap<String, String>,
    /// Card **W44-CHAIN-NESTED-AGGREGATE**: members declared with no `*`, no
    /// array modifier and no rejecting qualifier whose specifier list resolves
    /// to a named `struct` tag (`struct TAG m;` or an agreeing struct typedef
    /// `T_t m;`), mapped to `TAG`. Used by [`crate::indirect_chain_access`] to
    /// step across an embedded record sub-object (`.`) without a dereference.
    /// Unions, anonymous aggregates, pointer/array/qualified members and
    /// unresolved typedefs are absent by construction.
    record_fields: BTreeMap<String, String>,
    /// Card **W44-CHAIN-SUBSCRIPT**: fixed-size, single-dimension, unqualified
    /// array-of-record members (`struct TAG m[N];` or agreeing struct typedef
    /// `T_t m[N];`), mapped to `TAG`. Used by [`crate::indirect_chain_access`]
    /// to step into an embedded struct array element without a pointer
    /// dereference. Unions, flexible arrays, multi-dimensional arrays,
    /// `volatile`/`_Atomic` members and unresolved typedefs are absent by
    /// construction.
    record_array_fields: BTreeMap<String, String>,
    /// Card **W44-CHAIN-SUBSCRIPT**: fixed-size, single-dimension, unqualified
    /// array-of-record-pointer members (`struct TAG *m[N];` or `T_t *m[N];`),
    /// mapped to `TAG`. Used by [`crate::indirect_chain_access`] for
    /// `a->b[i]->c` chains; the `->` after `[i]` carries a pointer link
    /// obligation.
    record_pointer_array_fields: BTreeMap<String, String>,
    /// Card **W44-CHAIN-SUBSCRIPT**: fixed-size, single-dimension, unqualified
    /// scalar array members (`int m[N];`, `char m[N];`, etc.). Used by
    /// [`crate::indirect_chain_access`] for terminal `a->b[i]` scalar reads and
    /// writes as a same-object step.
    scalar_array_fields: BTreeSet<String>,
    /// Members declared with *exactly one* `*` over a specifier list this
    /// reader resolves to a `struct` tag or to an arithmetic/enumeration type,
    /// with no array modifier and no rejecting qualifier. Such a member holds
    /// exactly one pointer value, so a store into it replaces exactly one
    /// identity. `void *`, multi-star, function-pointer, array, bitfield and
    /// unresolved-typedef members are absent by construction. Used only by the
    /// aggregate-store rule in [`crate::aggregate_store`].
    single_pointer_fields: BTreeSet<String>,
    /// Rule 68b: members declared `A * name` through an alias whose own
    /// declaration defines an aggregate, or whose declarations all name one
    /// struct. Read only by [`crate::aggregate_store::admitted_field`].
    defined_alias_pointer_fields: BTreeSet<String>,
    /// Members declared **exactly** `void * name` — the specifier list is the
    /// single token `void`, exactly one star, no array modifier and no
    /// rejecting qualifier (card ALIAS-AGGREGATE). Such a member holds exactly
    /// one pointer value, so a store into it replaces exactly one identity,
    /// but its declared type names no pointee, so no *read* of it can be
    /// matched against a callee's declared parameter type. Every typedef this
    /// reader will not resolve, `const void *`, `void **` and every other
    /// opaque spelling are absent by construction: only the literal one-token
    /// `void` specifier list is admitted here. Used only by the aggregate-store
    /// rule in [`crate::aggregate_store`], and there only on the *store* side.
    void_pointer_fields: BTreeSet<String>,
    /// Members declared with **no** `*`, no array modifier and no rejecting
    /// qualifier, over a specifier list this reader committed to as a
    /// **non-pointer object type** ([`TypedAccessModel::is_non_pointer_object`]).
    /// Such a member is a sub-object of the record that can never itself *be* a
    /// pointer this projection links, so its *address* denotes storage disjoint
    /// from every linkable member. Pointer members (including pointer
    /// typedefs), arrays, bitfields and every typedef this reader will not
    /// resolve are absent by construction. Used only by the member-address rule
    /// in [`crate::aggregate_store`].
    ///
    /// Card **ABI-TYPEDEF-ADDRESS-OF-MEMBER** widened the specifier side of
    /// this set from `struct TAG`/arithmetic to every non-pointer object type
    /// the reader commits to — a `union TAG` member and a member whose typedef
    /// *defines* its own `struct`/`union`/`enum` join it. The disjointness
    /// argument reads only "this member is not a pointer", never the member's
    /// own shape, so it is indifferent to which of those the member is.
    non_pointer_fields: BTreeSet<String>,
    /// Card **FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS**: the body was read past
    /// at least one function-pointer member declaration, which joins no class.
    /// Rule 5g's flow-refusing scalar member store keeps its base domain of
    /// records read with every member (see [`scalar_member_store_base`]).
    function_pointer_members: bool,
    /// Card **AG3-FUNCTION-POINTER-MEMBER-TEST**: members declared as an
    /// unqualified function-pointer declarator or through an unqualified
    /// function-pointer typedef. Strictly disjoint from every value/store
    /// class (`scalar_fields`, `borrowable_fields`, `single_pointer_fields`,
    /// `void_pointer_fields`, `non_pointer_fields`, `record_pointer_fields`).
    /// Read only as a truth/NULL value in controlling expressions, carrying
    /// each dereferenced base's obligation.
    function_pointer_fields: BTreeSet<String>,
    /// Card **W44-CALL-RESULT-UNION-PATH**: aggregate-store-only reading of a
    /// `struct` body that contains an inline aggregate (`struct`/`union`/`enum`
    /// `{ ... }`). `complete` remains `false` so every shared consumer keeps
    /// its exact answer.
    inline_aggregate: Option<crate::call_result_union_path::InlineAggregateRecord>,
    /// Card **W44-CALL-RESULT-UNION-PATH**: named `union TAG NAME;` members
    /// declared in a complete `struct`, mapped to `TAG`.
    named_union_members: BTreeMap<String, String>,
    /// Card **W44-CALL-RESULT-UNION-PATH**: parsed arms of a single-definition
    /// `union TAG { ... }`, used only when a `struct` embeds `union TAG u;`.
    union_body: Option<crate::call_result_union_path::UnionBodyInfo>,
    /// Card **W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED**: per-member
    /// classification of one single-definition, non-`union` `struct` body for
    /// [`crate::legacy_sub_object_store`]. `complete` remains unchanged so
    /// every shared consumer keeps its exact answer.
    sub_object_store_members: Option<BTreeMap<String, SubObjectMemberClass>>,
    /// Card **W44-CHAIN-INCOMPLETE-RECORD**: chain-only member classification
    /// of a single-definition, non-`union` `struct` body whose only unreadable
    /// siblings are bitfields, function-pointer declarators, or inline
    /// aggregates. `complete` remains unchanged so every shared consumer keeps
    /// its exact answer.
    chain_members: Option<ChainRecordMembers>,
}

/// Card **W44-CHAIN-INCOMPLETE-RECORD**: chain-only member classification of a
/// single-definition, non-`union` `struct` body whose only unreadable siblings
/// are bitfields, function-pointer declarators, or inline aggregates.
///
/// Every bitfield, function-pointer, inline-aggregate, `volatile`/`_Atomic`,
/// duplicate, or anonymous-aggregate-colliding member is omitted and scrubbed
/// so accesses to those members stay refused.
#[derive(Clone, Debug, Default)]
struct ChainRecordMembers {
    scalar_fields: BTreeSet<String>,
    borrowable_fields: BTreeSet<String>,
    record_pointer_fields: BTreeMap<String, String>,
    record_fields: BTreeMap<String, String>,
    record_array_fields: BTreeMap<String, String>,
    record_pointer_array_fields: BTreeMap<String, String>,
    scalar_array_fields: BTreeSet<String>,
    single_pointer_fields: BTreeSet<String>,
    void_pointer_fields: BTreeSet<String>,
    /// Card **W44-CALL-ARGUMENT-UNTYPED-ACTUAL**: non-pointer, non-array,
    /// non-`volatile`, non-`_Atomic` members over a specifier list committed to
    /// by [`TypedAccessModel::is_non_pointer_object`].
    non_pointer_fields: BTreeSet<String>,
}

/// Card **W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED**: per-member classification
/// of one single-definition, non-`union` `struct` body for
/// [`crate::legacy_sub_object_store`].
///
/// Unlike [`RecordInfo::complete`] (which is total-or-reject for shared
/// consumers), a `struct` body with an unreadable sibling member (a function
/// pointer, bitfield, inline aggregate, or attribute-annotated member) still
/// exposes its cleanly parsed top-level scalar, enum-typedef, and
/// single-pointer siblings. Every unreadable sibling is recorded as
/// `Unreadable` and refused on access; any duplicate top-level member name or
/// collision with an identifier inside an anonymous inline aggregate is also
/// refused (`Unreadable`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubObjectMemberClass {
    /// Non-pointer, non-array, non-`volatile`, non-`_Atomic` arithmetic,
    /// `enum`, or agreeing defining-typedef `enum` member.
    Scalar,
    /// Single-level, non-array, non-`volatile`, non-`_Atomic` pointer member
    /// (typed pointer, `void *`, record pointer, or single-pointer typedef).
    Pointer,
    /// Any member whose declaration is not cleanly resolved as `Scalar` or
    /// `Pointer` (function pointer, bitfield, inline aggregate, array,
    /// multi-star pointer, `volatile`/`_Atomic`, unresolved typedef, or
    /// duplicate/colliding name). Always refused by sub-object store.
    Unreadable,
}

/// What one `typedef` declaration of this unit names, as far as this reader is
/// willing to commit to it (card **ABI-TYPEDEF-ADDRESS-OF-MEMBER**).
///
/// Before that card the table held only the specifier-list reading, and every
/// other shape — an aggregate the typedef itself *defines* above all — recorded
/// the absent reading `None`. Recording the aggregate case distinctly keeps
/// [`TypedAccessModel::classify_specifiers`] answering exactly what it answered
/// before (an aggregate definition is [`DeclaredType::Opaque`], as an
/// unresolved name was), while letting the *one* premise that needs no more
/// than "this is an object type and it is not a pointer" —
/// [`TypedAccessModel::is_non_pointer_object`] — commit to it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TypedefTarget {
    /// The specifier tokens the typedef expands to, with no declarator at all.
    /// Exactly the reading this table held before the card above.
    Specifiers(Vec<String>),
    /// A `struct`, `union` or `enum` the typedef declaration itself defines,
    /// with the declarator exactly the typedef name — `typedef union { … } t;`
    /// and `typedef struct tag { … } t;`.
    ///
    /// The payload is the definition's *head* — the tag keyword, and the tag
    /// when the definition carries one (`"union"`, `"struct msgpack_packer"`).
    /// It is carried so that two disagreeing declarations of one name still
    /// disagree under this enum's `PartialEq`, and it is the only part of the
    /// definition read: a member of such a type is not a pointer whatever its
    /// body holds.
    Aggregate(String),
    /// Card **W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS**: an anonymous
    /// defining `struct` typedef (`typedef struct { … } NAME;`), keyed by its
    /// synthetic non-identifier record key (`@anon:<NAME>`) in
    /// [`TypedAccessModel::records`]. Unions and enums remain `Aggregate`.
    AnonymousStruct(String),
}

/// Synthetic record key for an anonymous `typedef struct { … } NAME;`.
/// Leading `@` guarantees it never collides with any C identifier tag.
fn anon_struct_key(name: &str) -> String {
    format!("@anon:{name}")
}

/// Card **W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED**: synthetic record key for an
/// anonymous defining pointer typedef `typedef [const] struct { … } * NAME;`.
/// Leading `@` guarantees it never collides with any C identifier tag or with
/// `@anon:<NAME>`.
fn anon_ptr_struct_key(name: &str) -> String {
    format!("@anon_ptr:{name}")
}

/// The member classifications one readable record body yields.
#[derive(Clone, Debug, Default)]
struct RecordMembers {
    scalar_fields: BTreeSet<String>,
    integer_fields: BTreeMap<String, IntegerClass>,
    borrowable_fields: BTreeSet<String>,
    record_pointer_fields: BTreeMap<String, String>,
    record_fields: BTreeMap<String, String>,
    record_array_fields: BTreeMap<String, String>,
    record_pointer_array_fields: BTreeMap<String, String>,
    scalar_array_fields: BTreeSet<String>,
    single_pointer_fields: BTreeSet<String>,
    defined_alias_pointer_fields: BTreeSet<String>,
    void_pointer_fields: BTreeSet<String>,
    non_pointer_fields: BTreeSet<String>,
    function_pointer_members: bool,
    function_pointer_fields: BTreeSet<String>,
    named_union_members: BTreeMap<String, String>,
}

/// Declaration facts of one preprocessed translation unit.
#[derive(Clone, Debug, Default)]
pub(crate) struct TypedAccessModel {
    records: BTreeMap<String, RecordInfo>,
    /// `None` marks a name this reader refuses to resolve.
    typedefs: BTreeMap<String, Option<TypedefTarget>>,
    /// Card **AG3-FUNCTION-POINTER-MEMBER-TEST**: typedef names whose every
    /// declaration in this unit is an unqualified function-pointer declarator
    /// (`typedef SPECIFIERS ( * NAME ) ( PARAMETERS );`). `false` is absorbing:
    /// a `volatile`/`_Atomic` qualifier or any conflicting typedef retires the
    /// name.
    function_pointer_typedefs: BTreeMap<String, bool>,
    enum_constants: BTreeSet<String>,
    /// Function names this unit declares, mapped to whether **every**
    /// declaration of that name the reader read returns exactly one `*` over a
    /// specifier list resolving to [`DeclaredType::Scalar`] (card
    /// **CONSTRUCTOR-RESIDUALS**). `false` is absorbing: a second, disagreeing
    /// or unreadable declaration of the same name retires the fact rather than
    /// competing with it, and a name absent here was never read at all. Used
    /// only by the dereference-of-a-call-result rule in
    /// [`crate::variadic_nested`].
    scalar_pointer_results: BTreeMap<String, bool>,
    // --- AG1-INDIRECT-MEMBER-ACCESS (rule 61) hook: begin ---
    /// The struct tag every `typedef` declaration of a name denotes, when each
    /// one is exactly `typedef struct TAG NAME;` or the defining
    /// `typedef struct TAG { … } NAME;`; `None` once any declaration of the
    /// name says anything else. Read only by
    /// [`crate::typedef_aggregate_base`]; the shared classifier is unchanged.
    struct_alias_heads: BTreeMap<String, Option<String>>,
    // --- AG1-INDIRECT-MEMBER-ACCESS (rule 61) hook: end ---
    // --- CG10-INDIRECT-ACCESS-SOLE-RESIDUALS r3 (rule 68) hook: begin ---
    /// The specifiers every `typedef` declaration of a name puts before its
    /// one `*` (`typedef char *flb_sds_t;`), `None` once a declaration says
    /// anything else. Read only by [`Self::read_record_body`]'s member
    /// classes ([`crate::pointer_typedef_member`]); the shared classifier
    /// still answers the name unresolved.
    pointer_typedefs: BTreeMap<String, Option<Vec<String>>>,
    // --- CG10-INDIRECT-ACCESS-SOLE-RESIDUALS r3 (rule 68) hook: end ---
    /// Card **W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED**: typedef names whose every
    /// declaration in this unit is a single-pointer defining `struct` typedef:
    /// `typedef [const] struct { … } * NAME;` or
    /// `typedef [const] struct TAG { … } * NAME;`.
    /// Maps `NAME -> Some((record_key, const_pointee))`; `None` once any
    /// declaration of `NAME` disagrees or has another shape. Read only by
    /// [`Self::record_pointer_typedef_tag`] for
    /// [`crate::legacy_sub_object_store::RecordRoots`]; no shared
    /// [`DeclaredType`] answer changes.
    defining_struct_pointer_typedefs: BTreeMap<String, Option<(String, bool)>>,
    /// Card **MAY-ALIAS-TYPEDEF-RECORD** (rule 5f): the unit's typedefs, read
    /// for [`FunctionTypes::pointed_records`] only. Shared, as the model is
    /// cloned for each function.
    record_types: Arc<RecordTypes>,
    /// Card **W44-CHAIN-UNDECLARED-ROOT**: file-scope object declarations read
    /// at brace depth 0 by the same declaration reader as locals. Conflicting
    /// redeclarations collapse to `DeclaredType::Opaque`, so only an
    /// unambiguous declaration can resolve a chain root.
    file_scope_variables: BTreeMap<String, DeclaredType>,
    /// Card **W44-CHAIN-UNDECLARED-ROOT** + **W44-CHAIN-SUBSCRIPT**:
    /// single-dimension unqualified file-scope arrays of a named `struct`
    /// (`struct T g[N]` / `T_t g[N]`), with `None` on conflicting redeclaration.
    file_scope_record_arrays: BTreeMap<String, Option<RecordArrayKind>>,
    /// Card **BASE-TYPE-READER-CENSUS**: names this unit declares at **file
    /// scope**, read by the same declaration reader the function bodies use.
    ///
    /// Census-only, and approximate **in the refusing direction**: a file-scope
    /// declaration this reader will not read is absent here, so the census
    /// reports its name `Unknown` rather than claiming a declaration it did not
    /// see. Nothing consults this table but the census.
    #[cfg(feature = "indirect-census")]
    census_file_scope: BTreeSet<String>,
}

/// Declared types of one function's formals and locals.
///
/// `None` means the reader met a declaration it could not read and therefore
/// refuses every access in that function.
#[derive(Clone, Debug, Default)]
pub(crate) struct FunctionTypes {
    variables: Option<BTreeMap<String, DeclaredType>>,
    /// Names this function may bind to a resource identity. An
    /// over-approximation: rejecting a name that could not in fact be bound
    /// only narrows the whitelist.
    bound: BTreeSet<String>,
    /// Card **W43-INDIRECT-ACCESS-GENERAL**: the names whose one level of
    /// indirection designates a scalar object — `SCALAR * name` or
    /// `SCALAR name [ N ]` — and `None` for a name declared more than once with
    /// different answers. A side table: no [`DeclaredType`] answer changes.
    elements: BTreeMap<String, Option<ScalarElement>>,
    /// Card **W44-CHAIN-SUBSCRIPT**: single-dimension, unqualified
    /// array-of-record locals and formals (`struct TAG a[N]` / `T_t a[N]`),
    /// distinguishing automatic locals (same-object) from formals (C11
    /// 6.7.6.3p7 pointer decay), with `None` on conflicting redeclaration.
    /// A side table: no [`DeclaredType`] answer changes.
    record_arrays: BTreeMap<String, Option<RecordArrayKind>>,
    /// Card **FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS**: the parameter list
    /// carries a function-pointer formal, which the reader now reads as an
    /// `Opaque` name instead of refusing the function. Rule 5g's
    /// flow-refusing store keeps its domain of functions read before that
    /// (see [`scalar_member_store_base`]).
    function_pointer_formals: bool,
    /// Card **MAY-ALIAS-TYPEDEF-RECORD** (rule 5f): the records the declared
    /// type of each name points to, read through typedefs. A name declared in
    /// two scopes has both answers. Empty when the reader refused this
    /// function's declarations.
    pointed: PointedNames,
    /// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: per-variable step
    /// classification collected independently of whole-function
    /// [`Self::is_readable`]. Unreadable sibling declarations (such as a
    /// function-pointer local or inline anonymous aggregate) poison only their
    /// own declared names to [`StepVarClass::Unreadable`] without erasing
    /// cleanly typed scalar counters and single-level pointers in the same
    /// function. Shared consumers continue to read [`Self::variables`] and
    /// [`Self::is_readable`] unchanged.
    step_vars: BTreeMap<String, StepVarClass>,
    /// Card **BASE-TYPE-READER-CENSUS**: the rule that refused this function's
    /// declarations, and the specifier-level cause of every name the reader
    /// answered `Opaque` for. Written by the reader at the return that decided
    /// it; read only by the census. Absent with the feature off.
    #[cfg(feature = "indirect-census")]
    pub(crate) census: DeclCensus,
}

/// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: per-variable classification for
/// counter and pointer steps, independent of whole-function
/// [`FunctionTypes::is_readable`].
///
/// Mirrors `QCore.IndexTraversalStepUntyped.StepVarClass`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepVarClass {
    /// Clean non-`volatile`, non-`_Atomic`, non-array, non-pointer arithmetic,
    /// `enum`, typedef'd scalar, or defining `enum` typedef.
    Scalar,
    /// Clean non-`volatile`, non-`_Atomic`, non-array single-level pointer to
    /// a scalar (including `const`-/`restrict`-qualified, typedef'd scalar,
    /// defining `enum` typedef, or agreeing scalar-pointer typedef).
    ScalarPointer,
    /// Clean non-`volatile`, non-`_Atomic`, non-array single-level pointer to
    /// a named `struct` (including `const`-/`restrict`-qualified, struct
    /// typedef, or agreeing struct-pointer typedef).
    RecordPointer,
    /// Clean non-`volatile`, non-`_Atomic` single-dimension scalar array
    /// (`SCALAR name[N]`). Never steppable in place; valid as `source` in
    /// `p = buf + n`.
    ScalarArray,
    /// Poisoned / unreadable / opaque / `void *` / multi-star / `volatile` /
    /// `_Atomic` / function pointer / struct-by-value / union / conflicting
    /// redeclaration. Always refused.
    Unreadable,
}

/// Arithmetic type keywords. `void`, `_Complex` and `_Imaginary` are absent by
/// decision: they are not admitted as scalar field or operand types.
const ARITHMETIC_KEYWORDS: &[&str] = &[
    "char", "short", "int", "long", "signed", "unsigned", "float", "double", "_Bool",
];

/// Qualifiers and storage classes that do not change the admitted class.
/// `volatile` and `_Atomic` are deliberately absent: they reject.
const IGNORED_SPECIFIERS: &[&str] = &[
    "const",
    "restrict",
    "__restrict",
    "__restrict__",
    "static",
    "register",
    "extern",
    "auto",
    "inline",
    "_Noreturn",
    "_Thread_local",
    "__extension__",
    "__inline",
    "__inline__",
];

const REJECTING_QUALIFIERS: &[&str] = &["volatile", "_Atomic"];

/// Declaration suffixes that carry no type and may stand between a
/// declarator's parameter list and its `;` or body.
const DECLARATION_SUFFIXES: &[&str] = &["__attribute__", "__attribute", "__asm__", "asm", "__asm"];

/// Keywords that can never name a declarator.
const RESERVED_WORDS: &[&str] = &[
    "auto",
    "break",
    "case",
    "char",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "register",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
    "_Alignas",
    "_Alignof",
    "_Atomic",
    "_Bool",
    "_Complex",
    "_Generic",
    "_Imaginary",
    "_Noreturn",
    "_Static_assert",
    "_Thread_local",
    "__extension__",
    "__inline",
    "__inline__",
    "__restrict",
    "__restrict__",
    "__typeof",
    "__typeof__",
    "typeof",
];

/// Punctuation admitted in a classified statement. `&`, `*`, `[`, `]`, `{`,
/// `}`, `,` and `;` are absent by decision; each would introduce an address,
/// an indirection, a subscript, an aggregate or a sequence this rule does not
/// model. `.` is absent because it is only ever consumed by an access match.
const ADMITTED_PUNCTUATION: &[&str] = &[
    "(", ")", "=", "+", "-", "/", "%", "<", ">", "!", "~", "^", "|", "?", ":",
];

/// Statement-token scan bound. A declaration candidate longer than this is
/// refused rather than read.
const DECLARATION_SCAN_LIMIT: usize = 4096;

/// Typedef resolution depth bound.
const TYPEDEF_DEPTH_LIMIT: usize = 8;

pub(crate) fn is_name(text: &str) -> bool {
    text.as_bytes()
        .first()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
        && !RESERVED_WORDS.contains(&text)
}

fn is_numeric_literal(text: &str) -> bool {
    text.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

// --- AG1-INDIRECT-MEMBER-ACCESS (rule 61) hook: begin ---
/// The struct tag one typedef reading names: exactly the specifiers
/// `struct TAG`, or a definition headed exactly `struct TAG`.
fn struct_head(resolved: Option<&TypedefTarget>) -> Option<String> {
    match resolved? {
        TypedefTarget::Specifiers(words) => match words.as_slice() {
            [keyword, tag] if keyword == "struct" && is_name(tag) => Some(tag.clone()),
            _ => None,
        },
        TypedefTarget::Aggregate(head) => {
            crate::typedef_aggregate_base::struct_tag_of_head(head).map(ToOwned::to_owned)
        }
        TypedefTarget::AnonymousStruct(_) => None,
    }
}
// --- AG1-INDIRECT-MEMBER-ACCESS (rule 61) hook: end ---

/// Read one `typedef` declaration that **defines** the aggregate it names
/// (card **ABI-TYPEDEF-ADDRESS-OF-MEMBER**).
///
/// `slice` is the token run strictly between `typedef` and the `;` that ends
/// the declaration, whose last token the caller has already checked is a name.
/// The shape recognised is exactly
///
/// ```text
/// struct|union|enum [TAG] { … } NAME
/// ```
///
/// with the matching `}` immediately before `NAME`, so nothing — no `*`, no
/// `[`, no second declarator — stands between the aggregate and the declared
/// name. A `typedef struct { … } *p;`, a `typedef struct { … } a, *b;` and a
/// `typedef struct { … } a[4];` are all refused here and keep the absent
/// reading they had.
///
/// The body is **not** read: this reading commits only to "the name denotes an
/// object type with no pointer level", which is all
/// [`TypedAccessModel::is_non_pointer_object`] consumes.
fn read_aggregate_definition(slice: &[&str]) -> Option<TypedefTarget> {
    let keyword = *slice.first()?;
    if !matches!(keyword, "struct" | "union" | "enum") {
        return None;
    }
    let (head, open) = match slice.get(1) {
        Some(&"{") => (keyword.to_owned(), 1usize),
        Some(text) if is_name(text) && slice.get(2) == Some(&"{") => {
            (format!("{keyword} {text}"), 2)
        }
        _ => return None,
    };
    // The matching `}` must be the token immediately before the declared name,
    // which is the last token of the slice.
    if matching_close(slice, open, "{", "}")? + 2 != slice.len() {
        return None;
    }
    if keyword == "struct" && open == 1 {
        let name = *slice.last()?;
        if !is_name(name) {
            return None;
        }
        return Some(TypedefTarget::AnonymousStruct(anon_struct_key(name)));
    }
    Some(TypedefTarget::Aggregate(head))
}

/// Card **W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED**: read one `typedef`
/// declaration that defines a `struct` and declares a single-pointer typedef
/// to it:
///
/// ```text
/// [const] struct [TAG] { … } * NAME
/// ```
///
/// Returns `Some((record_key, const_pointee))` where `record_key` is `TAG` for
/// a tagged `struct` or `@anon_ptr:<NAME>` for an untagged `struct`. Unions,
/// enums, `volatile`/`_Atomic`, multi-star pointers, qualified pointers
/// (`* const NAME`), arrays, and multi-declarator typedefs all return `None`.
fn read_defining_struct_pointer_typedef(slice: &[&str]) -> Option<(String, bool)> {
    let (const_pointee, rest) = if slice.first() == Some(&"const") {
        (true, &slice[1..])
    } else {
        (false, slice)
    };
    if *rest.first()? != "struct" {
        return None;
    }
    let (key, open) = match rest.get(1) {
        Some(&"{") => {
            let name = *rest.last()?;
            if !is_name(name) {
                return None;
            }
            (anon_ptr_struct_key(name), 1usize)
        }
        Some(tag) if is_name(tag) && rest.get(2) == Some(&"{") => ((*tag).to_owned(), 2usize),
        _ => return None,
    };
    let close = matching_close(rest, open, "{", "}")?;
    if close + 3 != rest.len() || rest[close + 1] != "*" || !is_name(rest[close + 2]) {
        return None;
    }
    Some((key, const_pointee))
}

/// Card **FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS**: the name one declaration
/// group declares when it is exactly a function-pointer declarator,
/// `SPECIFIERS ( * NAME ) ( PARAMETERS )`.
///
/// The specifier run is non-empty and holds only names and `*`; the
/// declarator is one `*` and one name in parentheses (no array, no
/// qualifier, no second level); the parameter list is balanced, closes the
/// group, and holds no `{`, `}`, `;`, `=` or `:`. Every other shape answers
/// `None`, so a caller that refused a parenthesised declaration before still
/// refuses everything this does not name.
fn function_pointer_declarator<'a>(group: &[&'a str]) -> Option<&'a str> {
    let open = group.iter().position(|text| *text == "(")?;
    // Specifiers are identifier tokens (keywords such as `void`, `struct`,
    // `const` included) and `*`.
    let identifier = |text: &str| {
        text.as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
    };
    if open == 0
        || group[..open]
            .iter()
            .any(|text| !(identifier(text) || *text == "*"))
    {
        return None;
    }
    let ["*", name, ")", "("] = group.get(open + 1..open + 5)? else {
        return None;
    };
    if !is_name(name) || RESERVED_WORDS.contains(name) {
        return None;
    }
    let close = matching_close(group, open + 4, "(", ")")?;
    if close + 1 != group.len()
        || group[open + 5..close]
            .iter()
            .any(|text| matches!(*text, "{" | "}" | ";" | "=" | ":"))
    {
        return None;
    }
    Some(name)
}

/// Card **AG3-FUNCTION-POINTER-MEMBER-TEST**: the name declared by a
/// function-pointer declarator carrying no rejecting qualifier (`volatile`,
/// `_Atomic`). A qualifier inside `(* ...)` is already rejected by
/// [`function_pointer_declarator`]; this additionally rejects a qualifier in
/// the leading specifier run (`volatile void (*cb)(int)`).
fn unqualified_function_pointer_declarator<'a>(group: &[&'a str]) -> Option<&'a str> {
    let open = group.iter().position(|text| *text == "(")?;
    if group[..open]
        .iter()
        .any(|text| REJECTING_QUALIFIERS.contains(text))
    {
        return None;
    }
    function_pointer_declarator(group)
}

/// One parameter list's declaration groups, split at the commas outside
/// parentheses, so a function-pointer formal's own parameter list stays in
/// its group. Without parentheses this is the plain comma split.
fn parameter_groups<'s, 'a>(parameters: &'s [&'a str]) -> Vec<&'s [&'a str]> {
    let mut groups = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (index, text) in parameters.iter().enumerate() {
        match *text {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                groups.push(&parameters[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    groups.push(&parameters[start..]);
    groups
}

/// The token on which [`TypedAccessModel::read_record_body`] refuses a whole
/// record body, if any: a `{`, `}`, `:` or `=` anywhere, or a parenthesis in
/// a member declaration that is not exactly a function-pointer declarator
/// ([`function_pointer_declarator`]). Shared with the record-body census so
/// that its `refused_on` is the reader's own answer.
pub(crate) fn record_body_refusal<'a>(body: &[&'a str]) -> Option<&'a str> {
    if let Some(offending) = body
        .iter()
        .find(|text| matches!(**text, "{" | "}" | ":" | "="))
    {
        return Some(offending);
    }
    body.split(|text| *text == ";")
        .filter(|member| member.iter().any(|text| matches!(*text, "(" | ")")))
        .find(|member| function_pointer_declarator(member).is_none())
        .and_then(|member| {
            member
                .iter()
                .find(|text| matches!(**text, "(" | ")"))
                .copied()
        })
}

pub(crate) fn matching_close(
    texts: &[&str],
    open_index: usize,
    open: &str,
    close: &str,
) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open_index) {
        if *text == open {
            depth += 1;
        } else if *text == close {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

impl TypedAccessModel {
    /// Read every record, typedef and enumeration constant declared in one
    /// preprocessed translation unit.
    pub(crate) fn read(texts: &[&str]) -> Self {
        let mut model = Self::default();
        model.read_typedefs(texts);
        model.read_records(texts);
        model.read_enum_constants(texts);
        model.read_scalar_pointer_results(texts);
        model.record_types = Arc::new(RecordTypes::read(texts));
        model.read_file_scope_variables(texts);
        #[cfg(feature = "indirect-census")]
        {
            model.census_file_scope = file_scope_names(&model, texts);
        }
        model
    }

    /// Card **W44-CHAIN-UNDECLARED-ROOT**: read file-scope object declarations
    /// at brace depth 0 using the same declaration reader as locals. Function
    /// prototypes/definitions and inline record definitions carry `(` or `{`
    /// and are skipped; conflicting redeclarations collapse to `Opaque`.
    fn read_file_scope_variables(&mut self, texts: &[&str]) {
        let mut variables = BTreeMap::new();
        let mut elements = BTreeMap::new();
        let mut record_arrays = BTreeMap::new();
        let mut census = DeclCensus::default();
        let mut depth = 0usize;
        for start in 0..texts.len() {
            match texts[start] {
                "{" => {
                    depth += 1;
                    continue;
                }
                "}" => {
                    depth = depth.saturating_sub(1);
                    continue;
                }
                _ => {}
            }
            if depth != 0 {
                continue;
            }
            if start > 0 && !matches!(texts[start - 1], "{" | "}" | ";") {
                continue;
            }
            if !is_declaration_candidate(texts, start) {
                continue;
            }
            let Some(end) = statement_end(texts, start) else {
                continue;
            };
            let _ = read_declaration(
                self,
                &texts[start..end],
                &mut variables,
                &mut elements,
                &mut record_arrays,
                &mut census,
            );
        }
        self.file_scope_variables = variables;
        self.file_scope_record_arrays = record_arrays;
    }

    /// Card **W44-CHAIN-UNDECLARED-ROOT**: the declared type of a file-scope
    /// object, if read unambiguously at brace depth 0.
    pub(crate) fn file_scope_declared_type(&self, name: &str) -> Option<&DeclaredType> {
        self.file_scope_variables.get(name)
    }

    /// Card **W44-CHAIN-UNDECLARED-ROOT** + **W44-CHAIN-SUBSCRIPT**: the
    /// record-array declaration of a file-scope object (`struct T g[N]` /
    /// `T_t g[N]`), if read unambiguously at brace depth 0.
    pub(crate) fn file_scope_record_array_element(&self, name: &str) -> Option<&RecordArrayKind> {
        self.file_scope_record_arrays.get(name)?.as_ref()
    }

    /// Whether this unit's declaration reader read `name` as a typedef name,
    /// resolved or not (integration of W44-COLLECTION-ALLOCATION onto
    /// W44-INDIRECT-CALL-ARGUMENT-ACCESS: a `sizeof` operand name is a type
    /// only when it is one of these or a tag).
    pub(crate) fn declares_typedef(&self, name: &str) -> bool {
        self.typedefs.contains_key(name)
    }

    /// The sole named struct a direct defining typedef denotes. This is a
    /// narrow source-frame view, not a change to the shared classifier: that
    /// classifier deliberately keeps defining aggregates opaque. Anonymous,
    /// union, pointer, conflicting aliases and incomplete/ambiguous tags refuse.
    pub(crate) fn defining_struct_alias(&self, alias: &str) -> Option<&str> {
        let Some(Some(TypedefTarget::Aggregate(head))) = self.typedefs.get(alias) else {
            return None;
        };
        let mut words = head.split_ascii_whitespace();
        if words.next()? != "struct" {
            return None;
        }
        let tag = words.next()?;
        if words.next().is_some() {
            return None;
        }
        let record = self.records.get(tag)?;
        (record.complete && record.definitions == 1 && !record.union_tag).then_some(tag)
    }

    // --- AG1-INDIRECT-MEMBER-ACCESS (rule 61) hook: begin ---
    /// The struct an alias names when **every** `typedef` declaration of it in
    /// this unit names that one struct (a forward `typedef struct TAG A;`, the
    /// defining `typedef struct TAG { … } A;`, or both), and the struct has
    /// exactly one complete, non-union definition here. Anonymous, union,
    /// pointer and disagreeing aliases refuse. Read only by
    /// [`crate::typedef_aggregate_base`].
    pub(crate) fn struct_alias_tag(&self, alias: &str) -> Option<&str> {
        let tag = self.struct_alias_heads.get(alias)?.as_deref()?;
        self.record_definition_is_complete(tag).then_some(tag)
    }
    // --- AG1-INDIRECT-MEMBER-ACCESS (rule 61) hook: end ---

    // --- W44-CALL-RESULT-UNION-PATH hook: begin ---
    /// Aggregate-store-only struct alias lookup: accepts a single-definition
    /// `struct` whose body is either complete or readable past an inline
    /// aggregate (`call_result_union_path`).
    pub(crate) fn struct_alias_tag_for_aggregate_store(&self, alias: &str) -> Option<&str> {
        let tag = self.struct_alias_heads.get(alias)?.as_deref()?;
        self.record_readable_for_aggregate_store(tag).then_some(tag)
    }
    // --- W44-CALL-RESULT-UNION-PATH hook: end ---

    /// Whether this unit declares `name` at file scope, as far as the same
    /// declaration reader will read it. Card **BASE-TYPE-READER-CENSUS**;
    /// census-only.
    #[cfg(feature = "indirect-census")]
    pub(crate) fn census_declares_at_file_scope(&self, name: &str) -> bool {
        self.census_file_scope.contains(name)
    }

    /// Read the return type of every function declaration or definition this
    /// reader can commit to (card **CONSTRUCTOR-RESIDUALS**).
    ///
    /// The shape read is `PREFIX NAME ( … ) ;` or `PREFIX NAME ( … ) {`, with
    /// only type-free attribute or assembler suffixes in between — the same
    /// declarator shape [`crate::legacy_declared_abi`] reads for the ABI
    /// comparison, except that the *pointee* is classified here instead of
    /// being projected away. `PREFIX` is walked backwards from the name over
    /// stars, qualifiers, storage classes, tag keywords and typedef names, and
    /// an empty prefix means "not a declaration" — which is exactly what
    /// separates `f(x);` from `int *f(int);`.
    ///
    /// Everything the reader will not commit to records `false`, never absence:
    /// a `typedef`, a prefix whose stars are not exactly one, a specifier list
    /// classifying to anything but [`DeclaredType::Scalar`], a K&R definition
    /// (whose parameter list is followed by a declaration run rather than `;`
    /// or `{`), and a second declaration of the same name that disagrees. A
    /// name that occurs only as a call is never recorded at all, so the
    /// admission that reads this map refuses it.
    fn read_scalar_pointer_results(&mut self, texts: &[&str]) {
        for index in 0..texts.len() {
            if !is_name(texts[index]) || texts.get(index + 1) != Some(&"(") {
                continue;
            }
            let Some(close) = matching_close(texts, index + 1, "(", ")") else {
                continue;
            };
            let mut after = close + 1;
            while let Some(introducer) = texts.get(after) {
                if !DECLARATION_SUFFIXES.contains(introducer) || texts.get(after + 1) != Some(&"(")
                {
                    break;
                }
                let Some(suffix_close) = matching_close(texts, after + 1, "(", ")") else {
                    break;
                };
                after = suffix_close + 1;
            }
            if !matches!(texts.get(after), Some(&";") | Some(&"{")) {
                continue;
            }
            let mut start = index;
            while start > 0 {
                let previous = texts[start - 1];
                if previous == "*"
                    || IGNORED_SPECIFIERS.contains(&previous)
                    || REJECTING_QUALIFIERS.contains(&previous)
                    || matches!(previous, "struct" | "union" | "enum" | "typedef")
                    || (is_name(previous) && !RESERVED_WORDS.contains(&previous))
                    || ARITHMETIC_KEYWORDS.contains(&previous)
                    || previous == "void"
                {
                    start -= 1;
                    continue;
                }
                break;
            }
            if start == index {
                continue;
            }
            // A declaration begins a statement. Without this the reader would
            // mistake `return * f ( ) ;` and `x = a * f ( ) ;` for declarations
            // of `f`, and — because `false` is absorbing — would retire the
            // real declaration's fact from somewhere else in the unit. Both
            // directions stay fail-closed either way; this only keeps the
            // reader from losing a fact it did read.
            if start > 0 && !matches!(texts[start - 1], ";" | "{" | "}") {
                continue;
            }
            let prefix = &texts[start..index];
            let stars = prefix.iter().rev().take_while(|text| **text == "*").count();
            let specifiers = &prefix[..prefix.len() - stars];
            if specifiers.is_empty() {
                continue;
            }
            let scalar = stars == 1
                && !specifiers.contains(&"typedef")
                && !specifiers.contains(&"*")
                && matches!(
                    self.classify_specifiers(specifiers, 0),
                    DeclaredType::Scalar
                );
            self.scalar_pointer_results
                .entry(texts[index].to_owned())
                .and_modify(|agreed| *agreed &= scalar)
                .or_insert(scalar);
        }
    }

    /// Whether every declaration of `function` in this unit returns exactly one
    /// `*` over a scalar type, and there was at least one.
    pub(crate) fn scalar_pointer_result(&self, function: &str) -> bool {
        self.scalar_pointer_results
            .get(function)
            .copied()
            .unwrap_or(false)
    }

    /// Whether `specifiers` name an **object type that is not a pointer type**
    /// (card **ABI-TYPEDEF-ADDRESS-OF-MEMBER**).
    ///
    /// This is deliberately weaker than [`Self::classify_specifiers`] and is
    /// consulted by exactly one premise: a member declared with no `*` over
    /// such a specifier list is a sub-object of its record, so its *address*
    /// denotes storage C's object model keeps disjoint from every sibling
    /// member. That argument needs to know only that the member is not itself a
    /// pointer; it reads nothing about the member's own shape, size or
    /// contents, so an aggregate, a `union` and an `enum` all satisfy it as
    /// exactly as an `int` does.
    ///
    /// What it still refuses, each fail-closed:
    ///
    /// * a **pointer typedef** — `typedef struct s *p; … p m;` declares a
    ///   member with no `*` that *is* a pointer, and `&x->m` would then be the
    ///   `struct s **` laundering shape the member-address rule exists to
    ///   refuse. [`Self::read_typedefs`] records such a typedef unresolved, and
    ///   an unresolved name is refused here;
    /// * a **function-pointer typedef**, an **array typedef** and a
    ///   **multi-declarator typedef** — unresolved for the same reason;
    /// * a name typedef'd twice to disagreeing targets — unresolved;
    /// * a name with no typedef in this unit at all;
    /// * `void`, which is not an object type.
    fn is_non_pointer_object(&self, specifiers: &[&str], depth: usize) -> bool {
        if specifiers
            .iter()
            .any(|text| REJECTING_QUALIFIERS.contains(text))
        {
            return false;
        }
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        match core.as_slice() {
            // A tagged aggregate. `struct TAG` already classified `Record`;
            // `union TAG` and `enum TAG` are the members this widening adds,
            // and both are object types with no pointer level.
            ["struct", tag] | ["union", tag] | ["enum", tag] if is_name(tag) => true,
            ["enum"] => true,
            [name] if is_name(name) => {
                if depth >= TYPEDEF_DEPTH_LIMIT {
                    return false;
                }
                match self.typedefs.get(*name) {
                    // The head is read rather than assumed: only the three tag
                    // keywords name an aggregate, and nothing else may reach
                    // this arm.
                    Some(Some(TypedefTarget::Aggregate(head))) => matches!(
                        head.split(' ').next(),
                        Some("struct") | Some("union") | Some("enum")
                    ),
                    Some(Some(TypedefTarget::AnonymousStruct(_))) => true,
                    Some(Some(TypedefTarget::Specifiers(target))) => {
                        let target = target.iter().map(String::as_str).collect::<Vec<_>>();
                        self.is_non_pointer_object(&target, depth + 1)
                    }
                    _ => false,
                }
            }
            rest if !rest.is_empty()
                && rest.iter().all(|text| ARITHMETIC_KEYWORDS.contains(text)) =>
            {
                true
            }
            _ => false,
        }
    }

    fn read_typedefs(&mut self, texts: &[&str]) {
        for index in 0..texts.len() {
            if texts[index] != "typedef" {
                continue;
            }
            let Some(end) = statement_end(texts, index) else {
                continue;
            };
            let slice = &texts[index + 1..end];
            if let Some(name) = function_pointer_declarator(slice) {
                let unqualified = unqualified_function_pointer_declarator(slice).is_some();
                self.function_pointer_typedefs
                    .entry(name.to_owned())
                    .and_modify(|agreed| *agreed &= unqualified)
                    .or_insert(unqualified);
                self.defining_struct_pointer_typedefs
                    .insert(name.to_owned(), None);
                continue;
            }
            let Some(last) = slice.last() else { continue };
            if !is_name(last) {
                // A declarator this reader does not read. Nothing is recorded,
                // so every use of the declared name stays unresolved.
                continue;
            }
            self.function_pointer_typedefs
                .insert((*last).to_owned(), false);
            let specifiers = &slice[..slice.len() - 1];
            let resolved = if slice
                .iter()
                .any(|text| matches!(*text, "{" | "}" | "(" | ")" | "[" | "]" | "*" | ","))
            {
                // Card ABI-TYPEDEF-ADDRESS-OF-MEMBER: exactly one of the shapes
                // this branch used to discard is read — an aggregate the
                // typedef itself defines, whose declarator is the bare typedef
                // name. Every other shape (a pointer typedef, a
                // function-pointer typedef, an array typedef, a
                // multi-declarator typedef, an aggregate under a `*`) still
                // records the absent reading, exactly as before.
                read_aggregate_definition(slice)
            } else {
                Some(TypedefTarget::Specifiers(
                    specifiers.iter().map(|text| (*text).to_owned()).collect(),
                ))
            };
            // CG10-INDIRECT-ACCESS-SOLE-RESIDUALS r3 (rule 68) hook.
            crate::pointer_typedef_member::note_pointer_typedef(
                &mut self.pointer_typedefs,
                last,
                crate::pointer_typedef_member::typedef_shape(slice),
            );
            // AG1-INDIRECT-MEMBER-ACCESS (rule 61) hook.
            crate::typedef_aggregate_base::note_struct_alias_head(
                &mut self.struct_alias_heads,
                last,
                struct_head(resolved.as_ref()),
            );
            // W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED: record defining single-
            // pointer struct typedefs (`typedef [const] struct [TAG] { … } * A;`),
            // retiring `A` to `None` on any disagreeing or other-shape typedef.
            let defining_ptr = read_defining_struct_pointer_typedef(slice);
            match self.defining_struct_pointer_typedefs.get(*last) {
                Some(existing) if *existing == defining_ptr => {}
                Some(_) => {
                    self.defining_struct_pointer_typedefs
                        .insert((*last).to_owned(), None);
                }
                None => {
                    self.defining_struct_pointer_typedefs
                        .insert((*last).to_owned(), defining_ptr);
                }
            }
            match self.typedefs.get(*last) {
                Some(existing) if *existing == resolved => {}
                Some(existing) => {
                    // Card W44-CHAIN-TYPEDEF-ROOT: a forward `typedef struct TAG A;`
                    // and a defining `typedef struct TAG { … } A;` for the same
                    // struct tag agree on `struct TAG`. Any other combination
                    // (different tags, union vs struct, pointer/array typedef,
                    // anonymous aggregate, or already-disagreeing `None`) stays
                    // refused (`None`).
                    let merged = match (
                        struct_head(existing.as_ref()),
                        struct_head(resolved.as_ref()),
                    ) {
                        (Some(left), Some(right)) if left == right => {
                            Some(TypedefTarget::Aggregate(format!("struct {left}")))
                        }
                        _ => None,
                    };
                    self.typedefs.insert((*last).to_owned(), merged);
                }
                None => {
                    self.typedefs.insert((*last).to_owned(), resolved);
                }
            }
        }
    }

    fn read_records(&mut self, texts: &[&str]) {
        for index in 0..texts.len() {
            let tag_kind = texts[index];
            if tag_kind == "typedef" {
                let Some(end) = statement_end(texts, index) else {
                    continue;
                };
                let slice = &texts[index + 1..end];
                let rest = if slice.first() == Some(&"const") {
                    &slice[1..]
                } else {
                    slice
                };
                if rest.first() == Some(&"struct")
                    && rest.get(1) == Some(&"{")
                    && let Some(close) = matching_close(rest, 1, "{", "}")
                {
                    if close + 2 == rest.len()
                        && slice.first() == Some(&"struct")
                        && is_name(rest[close + 1])
                    {
                        let key = anon_struct_key(rest[close + 1]);
                        let body = rest[2..close].to_vec();
                        self.record_struct_definition(&key, false, &body);
                    } else if close + 3 == rest.len()
                        && rest[close + 1] == "*"
                        && is_name(rest[close + 2])
                    {
                        let key = anon_ptr_struct_key(rest[close + 2]);
                        let body = rest[2..close].to_vec();
                        self.record_struct_definition(&key, false, &body);
                    }
                }
                continue;
            }
            if tag_kind != "struct" && tag_kind != "union" {
                continue;
            }
            let Some(tag) = texts.get(index + 1).copied().filter(|tag| is_name(tag)) else {
                continue;
            };
            if texts.get(index + 2) != Some(&"{") {
                continue;
            }
            let Some(close) = matching_close(texts, index + 2, "{", "}") else {
                continue;
            };
            let body = texts[index + 3..close].to_vec();
            self.record_struct_definition(tag, tag_kind == "union", &body);
        }
    }

    fn record_struct_definition(&mut self, tag: &str, is_union: bool, body: &[&str]) {
        let entry = self.records.entry(tag.to_owned()).or_default();
        entry.definitions += 1;
        if is_union {
            entry.union_tag = true;
        }
        if entry.definitions > 1 {
            // The tag is ambiguous in this translation unit; refuse it.
            entry.complete = false;
            entry.scalar_fields.clear();
            entry.integer_fields.clear();
            entry.borrowable_fields.clear();
            entry.record_pointer_fields.clear();
            entry.record_fields.clear();
            entry.record_array_fields.clear();
            entry.record_pointer_array_fields.clear();
            entry.scalar_array_fields.clear();
            entry.single_pointer_fields.clear();
            entry.defined_alias_pointer_fields.clear();
            entry.void_pointer_fields.clear();
            entry.non_pointer_fields.clear();
            entry.function_pointer_members = false;
            entry.function_pointer_fields.clear();
            entry.inline_aggregate = None;
            entry.named_union_members.clear();
            entry.union_body = None;
            entry.sub_object_store_members = None;
            entry.chain_members = None;
            return;
        }
        if entry.union_tag {
            let parsed_union = self.read_union_body(body);
            let entry = self.records.entry(tag.to_owned()).or_default();
            entry.union_body = parsed_union;
            return;
        }
        // Card C-GATEWAY-INDIRECT-CENSUS-2: measurement only, compiled out
        // with the feature off, and taken before the reading rather than
        // after, so a refused body is seen at all.
        #[cfg(feature = "indirect-census")]
        crate::indirect_census::record_body(tag, body);
        if let Some(members) = self.read_record_body(body) {
            let entry = self.records.entry(tag.to_owned()).or_default();
            entry.complete = true;
            entry.scalar_fields = members.scalar_fields;
            entry.integer_fields = members.integer_fields;
            entry.borrowable_fields = members.borrowable_fields;
            entry.record_pointer_fields = members.record_pointer_fields;
            entry.record_fields = members.record_fields;
            entry.record_array_fields = members.record_array_fields;
            entry.record_pointer_array_fields = members.record_pointer_array_fields;
            entry.scalar_array_fields = members.scalar_array_fields;
            entry.single_pointer_fields = members.single_pointer_fields;
            entry.defined_alias_pointer_fields = members.defined_alias_pointer_fields;
            entry.void_pointer_fields = members.void_pointer_fields;
            entry.non_pointer_fields = members.non_pointer_fields;
            entry.function_pointer_members = members.function_pointer_members;
            entry.function_pointer_fields = members.function_pointer_fields;
            entry.named_union_members = members.named_union_members;
        } else {
            if let Some(inline_record) = self.read_inline_aggregate_record(body) {
                let entry = self.records.entry(tag.to_owned()).or_default();
                entry.inline_aggregate = Some(inline_record);
            }
            let chain_members = self.read_chain_record_body(body);
            let entry = self.records.entry(tag.to_owned()).or_default();
            entry.chain_members = chain_members;
        }
        let store_members = self.read_sub_object_store_members(body);
        let entry = self.records.entry(tag.to_owned()).or_default();
        entry.sub_object_store_members = store_members;
    }

    /// Card **W44-CHAIN-INCOMPLETE-RECORD**: chain-only member classification
    /// of a single-definition, non-`union` `struct` body whose only unreadable
    /// siblings are bitfields, function-pointer declarators, or inline
    /// aggregates.
    ///
    /// Clean non-`volatile`, non-`_Atomic` links and leaves are classified
    /// identically to [`Self::read_record_body`]. Any bitfield, function
    /// pointer, inline aggregate, duplicate top-level name, or identifier
    /// colliding with an anonymous inline aggregate is scrubbed so accesses to
    /// those members stay refused. Unbalanced braces/parentheses, `=` outside
    /// inline aggregates, non-function-pointer parenthesised members, or
    /// unparseable declarators refuse the whole record (`None`).
    fn read_chain_record_body(&self, body: &[&str]) -> Option<ChainRecordMembers> {
        let members = crate::call_result_union_path::split_top_level_members(body)?;
        let mut out = ChainRecordMembers::default();
        let mut seen_names = BTreeSet::new();
        let mut blocked_names = BTreeSet::new();

        for member in members {
            if member.is_empty() {
                continue;
            }
            if member.iter().any(|t| matches!(*t, "{" | "}")) {
                let open = member.iter().position(|t| *t == "{")?;
                let close = matching_close(member, open, "{", "}")?;
                let head = &member[..open];
                let inner = &member[open + 1..close];
                let tail = &member[close + 1..];
                if head.iter().any(|t| matches!(*t, "{" | "}" | "="))
                    || tail.iter().any(|t| matches!(*t, "{" | "}" | "="))
                {
                    return None;
                }
                if !head
                    .iter()
                    .any(|t| matches!(*t, "struct" | "union" | "enum"))
                {
                    return None;
                }
                if tail.is_empty() {
                    for &tok in inner {
                        if is_name(tok) {
                            blocked_names.insert(tok.to_owned());
                        }
                    }
                } else {
                    for &tok in tail {
                        if is_name(tok) {
                            blocked_names.insert(tok.to_owned());
                        }
                    }
                }
                continue;
            }
            if member.contains(&"=") {
                return None;
            }
            if member.contains(&":") {
                let mut paren_depth = 0usize;
                for &tok in member {
                    match tok {
                        "(" => paren_depth += 1,
                        ")" => paren_depth = paren_depth.checked_sub(1)?,
                        _ => {}
                    }
                }
                if paren_depth != 0 {
                    return None;
                }
                for &tok in member {
                    if is_name(tok) {
                        blocked_names.insert(tok.to_owned());
                    }
                }
                continue;
            }
            if member.iter().any(|t| matches!(*t, "(" | ")")) {
                let name = function_pointer_declarator(member)?;
                blocked_names.insert(name.to_owned());
                continue;
            }
            let mut groups = member.split(|t| *t == ",");
            let first = groups.next()?;
            let (specifiers, first_declarator) = split_declarator(first)?;
            let mut declarators = vec![first_declarator];
            for group in groups {
                declarators.push(read_declarator(group)?);
            }
            let qualified = specifiers
                .iter()
                .any(|text| REJECTING_QUALIFIERS.contains(text));
            let scalar_specifiers =
                !qualified && self.classify_specifiers(&specifiers, 0) == DeclaredType::Scalar;
            for declarator in declarators {
                let name = declarator.name?;
                if !seen_names.insert(name.clone()) {
                    blocked_names.insert(name);
                    continue;
                }
                if declarator.array {
                    if declarator.fixed_array && !qualified && declarator.dimensions == 1 {
                        if declarator.stars == 0 {
                            if scalar_specifiers {
                                out.scalar_array_fields.insert(name);
                            } else if let DeclaredType::Record(embedded) =
                                self.classify_specifiers(&specifiers, 0)
                            {
                                out.record_array_fields.insert(name, embedded);
                            } else if let Some(pointee) =
                                self.pointer_typedef_member_record_tag(&specifiers)
                            {
                                out.record_pointer_array_fields.insert(name, pointee);
                            }
                        } else if declarator.stars == 1
                            && let DeclaredType::Record(pointee) =
                                self.classify_specifiers(&specifiers, 0)
                        {
                            out.record_pointer_array_fields.insert(name, pointee);
                        }
                    }
                    continue;
                }
                if declarator.stars == 0 && !qualified && self.is_non_pointer_object(&specifiers, 0)
                {
                    out.non_pointer_fields.insert(name.clone());
                }
                if declarator.stars == 0
                    && !qualified
                    && let DeclaredType::Record(embedded) = self.classify_specifiers(&specifiers, 0)
                {
                    out.record_fields.insert(name.clone(), embedded);
                }
                if declarator.stars == 0 && scalar_specifiers {
                    out.scalar_fields.insert(name.clone());
                    out.borrowable_fields.insert(name);
                    continue;
                }
                if declarator.stars == 0
                    && !qualified
                    && self.is_function_pointer_typedef(&specifiers)
                {
                    blocked_names.insert(name);
                    continue;
                }
                if declarator.stars == 0
                    && !qualified
                    && let Some(pointee) = self.pointer_typedef_member_pointee(&specifiers)
                {
                    if crate::pointer_typedef_member::single_pointer_member(true, true, pointee) {
                        if let Some(record_tag) =
                            self.pointer_typedef_member_record_tag(&specifiers)
                        {
                            out.record_pointer_fields.insert(name.clone(), record_tag);
                        }
                        out.single_pointer_fields.insert(name.clone());
                        out.borrowable_fields.insert(name);
                    }
                    continue;
                }
                if declarator.stars >= 1 && !qualified {
                    if let DeclaredType::RecordPointer(pointee) =
                        self.declared_type(&specifiers, declarator.stars, false)
                    {
                        out.record_pointer_fields.insert(name.clone(), pointee);
                    }
                    if declarator.stars == 1
                        && (matches!(
                            self.classify_specifiers(&specifiers, 0),
                            DeclaredType::Record(_) | DeclaredType::Scalar
                        ) || crate::pointer_typedef_member::defining_enum_pointer_member(
                            self.is_defining_enum_alias(&specifiers, 0),
                            true,
                            !qualified,
                        ))
                    {
                        out.single_pointer_fields.insert(name.clone());
                    }
                    if declarator.stars == 1 && !qualified && specifiers == ["void"] {
                        out.void_pointer_fields.insert(name.clone());
                    }
                    out.borrowable_fields.insert(name);
                }
            }
        }

        for blocked in &blocked_names {
            out.scalar_fields.remove(blocked);
            out.borrowable_fields.remove(blocked);
            out.record_pointer_fields.remove(blocked);
            out.record_fields.remove(blocked);
            out.record_array_fields.remove(blocked);
            out.record_pointer_array_fields.remove(blocked);
            out.scalar_array_fields.remove(blocked);
            out.single_pointer_fields.remove(blocked);
            out.void_pointer_fields.remove(blocked);
            out.non_pointer_fields.remove(blocked);
        }
        Some(out)
    }

    /// Card **W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED**: classify each
    /// top-level member of a single-definition, non-`union` `struct` body
    /// independently for [`crate::legacy_sub_object_store`].
    ///
    /// Unreadable sibling members (function pointers, bitfields, inline
    /// aggregates, attribute-annotated members) are recorded as
    /// [`SubObjectMemberClass::Unreadable`] (or omitted, which queries as
    /// `Unreadable`) without rejecting cleanly typed scalar, enum-typedef, or
    /// single-pointer siblings of the same `struct`. Malformed bodies
    /// (unbalanced braces/parentheses or trailing tokens) return `None`.
    fn read_sub_object_store_members(
        &self,
        body: &[&str],
    ) -> Option<BTreeMap<String, SubObjectMemberClass>> {
        let members = crate::call_result_union_path::split_top_level_members(body)?;
        let mut fields: BTreeMap<String, SubObjectMemberClass> = BTreeMap::new();
        let mut blocked_names: BTreeSet<String> = BTreeSet::new();
        let record_field = |fields: &mut BTreeMap<String, SubObjectMemberClass>,
                            name: String,
                            class: SubObjectMemberClass| {
            fields
                .entry(name)
                .and_modify(|seen| *seen = SubObjectMemberClass::Unreadable)
                .or_insert(class);
        };

        for member in members {
            if member.is_empty() {
                continue;
            }
            if member.iter().any(|t| matches!(*t, "{" | "}")) {
                let open = member.iter().position(|t| *t == "{")?;
                let close = matching_close(member, open, "{", "}")?;
                let inner = &member[open + 1..close];
                let tail = &member[close + 1..];
                if tail.is_empty() {
                    // Anonymous inline aggregate: block any identifier inside
                    // so no top-level member can collide with it.
                    for &tok in inner {
                        if is_name(tok) {
                            blocked_names.insert(tok.to_owned());
                        }
                    }
                } else {
                    // Named inline aggregate: mark the member name(s) unreadable.
                    for &tok in tail {
                        if is_name(tok) {
                            record_field(
                                &mut fields,
                                tok.to_owned(),
                                SubObjectMemberClass::Unreadable,
                            );
                        }
                    }
                }
                continue;
            }
            if member.iter().any(|t| matches!(*t, ":" | "=" | "(" | ")")) {
                let mut paren_depth = 0usize;
                for &tok in member {
                    match tok {
                        "(" => paren_depth += 1,
                        ")" => paren_depth = paren_depth.checked_sub(1)?,
                        _ => {}
                    }
                }
                if paren_depth != 0 {
                    return None;
                }
                if let Some(name) = function_pointer_declarator(member) {
                    record_field(
                        &mut fields,
                        name.to_owned(),
                        SubObjectMemberClass::Unreadable,
                    );
                }
                continue;
            }
            let mut groups = member.split(|t| *t == ",");
            let Some(first) = groups.next() else {
                continue;
            };
            let Some((specifiers, first_decl)) = split_declarator(first) else {
                continue;
            };
            let mut declarators = vec![first_decl];
            let mut all_ok = true;
            for group in groups {
                if let Some(decl) = read_declarator(group) {
                    declarators.push(decl);
                } else {
                    all_ok = false;
                    break;
                }
            }
            if !all_ok {
                continue;
            }
            let qualified = specifiers
                .iter()
                .any(|text| REJECTING_QUALIFIERS.contains(text));
            let scalar_specifiers = !qualified && self.is_scalar_value_type(&specifiers);
            for declarator in declarators {
                let Some(name) = declarator.name.clone() else {
                    continue;
                };
                if declarator.array || qualified {
                    record_field(&mut fields, name, SubObjectMemberClass::Unreadable);
                    continue;
                }
                if declarator.stars == 0 {
                    if scalar_specifiers {
                        record_field(&mut fields, name, SubObjectMemberClass::Scalar);
                    } else if self
                        .classify_single_pointer_member(&specifiers, &declarator)
                        .is_some()
                    {
                        record_field(&mut fields, name, SubObjectMemberClass::Pointer);
                    } else {
                        record_field(&mut fields, name, SubObjectMemberClass::Unreadable);
                    }
                } else if declarator.stars == 1 {
                    let is_pointer = matches!(
                        self.classify_specifiers(&specifiers, 0),
                        DeclaredType::Record(_) | DeclaredType::Scalar
                    ) || self.is_defining_enum_alias(&specifiers, 0)
                        || specifiers == ["void"]
                        || matches!(
                            self.declared_type(&specifiers, 1, false),
                            DeclaredType::RecordPointer(_)
                        );
                    record_field(
                        &mut fields,
                        name,
                        if is_pointer {
                            SubObjectMemberClass::Pointer
                        } else {
                            SubObjectMemberClass::Unreadable
                        },
                    );
                } else {
                    record_field(&mut fields, name, SubObjectMemberClass::Unreadable);
                }
            }
        }

        for blocked in blocked_names {
            if fields.contains_key(&blocked) {
                fields.insert(blocked, SubObjectMemberClass::Unreadable);
            }
        }
        Some(fields)
    }

    /// Read every member declaration of one record body, or refuse the record.
    ///
    /// The result is all-or-nothing on purpose: a body carrying a bitfield, a
    /// nested anonymous aggregate or any declarator this reader cannot resolve
    /// yields `None`, and the whole record is then inadmissible. Reading only
    /// the members it understands would risk attributing a scalar type to a
    /// name it had actually misparsed.
    ///
    /// Card **FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS** (ledger
    /// `RECORD-BODY-TOTAL-OR-REJECT`): the one exception is a member
    /// declaration that is exactly a function-pointer declarator
    /// ([`function_pointer_declarator`]). It is parsed whole — its name and
    /// its extent are certain, and no other member's tokens are inside it —
    /// and joins **no** class, so every access of it keeps its refusal; every
    /// other member is classified exactly as in the same body without it. A
    /// function pointer holds a code address, never an object the projection
    /// tracks, and a store into it stays refused (it is in no store class).
    fn read_record_body(&self, body: &[&str]) -> Option<RecordMembers> {
        if record_body_refusal(body).is_some() {
            return None;
        }
        let mut scalar_fields = BTreeSet::new();
        let mut integer_fields = BTreeMap::new();
        let mut borrowable_fields = BTreeSet::new();
        let mut record_pointer_fields = BTreeMap::new();
        let mut record_fields = BTreeMap::new();
        let mut record_array_fields = BTreeMap::new();
        let mut record_pointer_array_fields = BTreeMap::new();
        let mut scalar_array_fields = BTreeSet::new();
        let mut single_pointer_fields = BTreeSet::new();
        let mut defined_alias_pointer_fields = BTreeSet::new();
        let mut void_pointer_fields = BTreeSet::new();
        let mut non_pointer_fields = BTreeSet::new();
        let mut function_pointer_members = false;
        let mut function_pointer_fields = BTreeSet::new();
        let mut named_union_members = BTreeMap::new();
        for member in body.split(|text| *text == ";") {
            if member.is_empty() {
                continue;
            }
            // A parenthesised member passed `record_body_refusal`, so it is
            // exactly one function-pointer declarator: it joins no value/store
            // class, and if unqualified it joins `function_pointer_fields` for
            // condition truth/NULL tests only (card AG3-FUNCTION-POINTER-MEMBER-TEST).
            if member.iter().any(|text| matches!(*text, "(" | ")")) {
                function_pointer_members = true;
                if let Some(name) = unqualified_function_pointer_declarator(member) {
                    function_pointer_fields.insert(name.to_owned());
                }
                continue;
            }
            let mut groups = member.split(|text| *text == ",");
            let first = groups.next()?;
            let (specifiers, first_declarator) = split_declarator(first)?;
            let mut declarators = vec![first_declarator];
            for group in groups {
                declarators.push(read_declarator(group)?);
            }
            let qualified = specifiers
                .iter()
                .any(|text| REJECTING_QUALIFIERS.contains(text));
            let scalar_specifiers =
                self.classify_specifiers(&specifiers, 0) == DeclaredType::Scalar;
            let integer_class = (!qualified)
                .then(|| self.integer_class(&specifiers))
                .flatten();
            for declarator in declarators {
                let name = declarator.name?;
                if declarator.array {
                    // Card W44-CHAIN-SUBSCRIPT: record fixed-size,
                    // single-dimension, unqualified array members for scalar
                    // arrays (`int m[N]`), embedded struct arrays (`struct T
                    // m[N]`), and struct-pointer arrays (`struct T *m[N]`).
                    // Flexible arrays (`m[]`), multi-dimensional arrays,
                    // unions, `volatile`/`_Atomic`, and unresolved typedefs
                    // stay absent.
                    if declarator.fixed_array && !qualified && declarator.dimensions == 1 {
                        if declarator.stars == 0 {
                            if scalar_specifiers {
                                scalar_array_fields.insert(name);
                            } else if let DeclaredType::Record(embedded) =
                                self.classify_specifiers(&specifiers, 0)
                            {
                                record_array_fields.insert(name, embedded);
                            } else if let Some(pointee) =
                                self.pointer_typedef_member_record_tag(&specifiers)
                            {
                                record_pointer_array_fields.insert(name, pointee);
                            }
                        } else if declarator.stars == 1
                            && let DeclaredType::Record(pointee) =
                                self.classify_specifiers(&specifiers, 0)
                        {
                            record_pointer_array_fields.insert(name, pointee);
                        }
                    }
                    continue;
                }
                // O04-B09B10: a member with no `*` is a sub-object of this
                // record. Its address denotes storage disjoint from every other
                // member, so handing it to a borrowing callee cannot disturb a
                // linked pointer member.
                //
                // Card ABI-TYPEDEF-ADDRESS-OF-MEMBER: the specifier premise is
                // [`Self::is_non_pointer_object`] rather than the
                // `Record`/`Scalar` classification, because the disjointness
                // argument reads only "this member is not a pointer". A
                // `union`-typed member and a member whose typedef defines its
                // own aggregate join the set; a pointer typedef, an array
                // member, a `volatile`/`_Atomic` member and every typedef this
                // reader will not resolve stay out of it.
                if declarator.stars == 0 && !qualified && self.is_non_pointer_object(&specifiers, 0)
                {
                    non_pointer_fields.insert(name.clone());
                    let core = specifiers
                        .iter()
                        .copied()
                        .filter(|text| !IGNORED_SPECIFIERS.contains(text))
                        .collect::<Vec<_>>();
                    if let ["union", utag] = core.as_slice()
                        && is_name(utag)
                    {
                        named_union_members.insert(name.clone(), (*utag).to_owned());
                    }
                    // Card W44-CHAIN-NESTED-AGGREGATE: record-valued `struct`
                    // members (`struct TAG m;` or struct-typedef `T_t m;`, no
                    // `*`, no array, no `volatile`/`_Atomic`). Unions,
                    // anonymous aggregates, and unresolved typedefs classify
                    // `Opaque` and stay absent.
                    if let DeclaredType::Record(embedded) = self.classify_specifiers(&specifiers, 0)
                    {
                        record_fields.insert(name.clone(), embedded);
                    }
                }
                if declarator.stars == 0 && scalar_specifiers {
                    if let Some(class) = integer_class {
                        integer_fields.insert(name.clone(), class);
                    }
                    scalar_fields.insert(name.clone());
                    borrowable_fields.insert(name);
                    continue;
                }
                // Card AG3-FUNCTION-POINTER-MEMBER-TEST: a member declared
                // through an unqualified function-pointer typedef joins
                // `function_pointer_fields` only, never a value/store class.
                if declarator.stars == 0
                    && !qualified
                    && self.is_function_pointer_typedef(&specifiers)
                {
                    function_pointer_fields.insert(name);
                    continue;
                }
                // CG10-INDIRECT-ACCESS-SOLE-RESIDUALS r3 (rule 68) /
                // W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS hook: a member
                // spelled through a pointer typedef every declaration of which
                // is `typedef SPEC * A;` is `SPEC * NAME`.
                if declarator.stars == 0
                    && !qualified
                    && let Some(pointee) = self.pointer_typedef_member_pointee(&specifiers)
                {
                    if crate::pointer_typedef_member::single_pointer_member(true, true, pointee) {
                        if let Some(record_tag) =
                            self.pointer_typedef_member_record_tag(&specifiers)
                        {
                            record_pointer_fields.insert(name.clone(), record_tag);
                        }
                        single_pointer_fields.insert(name.clone());
                        borrowable_fields.insert(name);
                    }
                    continue;
                }
                // A pointer member of any pointee type is readable as a value.
                // The member's own declaration must not be `volatile`/`_Atomic`.
                if declarator.stars >= 1 && !qualified {
                    // Exactly `struct TAG *` is additionally continuable: the
                    // access chain may follow it into `TAG`. `declared_type`
                    // commits to `RecordPointer` only for one star over a
                    // `struct` specifier, so unions, typedefs it will not
                    // resolve and deeper pointers are excluded here.
                    if let DeclaredType::RecordPointer(pointee) =
                        self.declared_type(&specifiers, declarator.stars, false)
                    {
                        record_pointer_fields.insert(name.clone(), pointee);
                    }
                    // Exactly one star over a specifier list this reader
                    // resolves, or over an agreeing defining-typedef `enum`
                    // alias (card AG1-POINTER-TYPEDEF-MEMBER: C11 6.2.5p16
                    // + 6.7.8p3 make `E *` a single pointer to a scalar).
                    // `void *`, defining `struct`/`union` aliases, and every
                    // typedef it will not resolve are excluded here.
                    if declarator.stars == 1
                        && (matches!(
                            self.classify_specifiers(&specifiers, 0),
                            DeclaredType::Record(_) | DeclaredType::Scalar
                        ) || crate::pointer_typedef_member::defining_enum_pointer_member(
                            self.is_defining_enum_alias(&specifiers, 0),
                            true,
                            !qualified,
                        ))
                    {
                        single_pointer_fields.insert(name.clone());
                    }
                    // W44-CALL-RESULT-INDIRECT-DESTINATION (rule 68b) hook.
                    if crate::defined_alias_member::single_pointer_member(
                        self.names_defined_object(&specifiers),
                        declarator.stars == 1,
                        !qualified,
                    ) {
                        defined_alias_pointer_fields.insert(name.clone());
                    }
                    // Card ALIAS-AGGREGATE: exactly one star over the literal
                    // one-token `void` specifier list. It is disjoint from
                    // `single_pointer_fields` by construction — `void`
                    // classifies `Opaque`, never `Record`/`Scalar` — and from
                    // `record_pointer_fields` for the same reason. `void **`,
                    // `const void *` and every typedef spelling are excluded.
                    if declarator.stars == 1 && !qualified && specifiers == ["void"] {
                        void_pointer_fields.insert(name.clone());
                    }
                    borrowable_fields.insert(name);
                }
            }
        }
        Some(RecordMembers {
            scalar_fields,
            integer_fields,
            borrowable_fields,
            record_pointer_fields,
            record_fields,
            record_array_fields,
            record_pointer_array_fields,
            scalar_array_fields,
            single_pointer_fields,
            defined_alias_pointer_fields,
            void_pointer_fields,
            non_pointer_fields,
            function_pointer_members,
            function_pointer_fields,
            named_union_members,
        })
    }

    fn is_function_pointer_typedef(&self, specifiers: &[&str]) -> bool {
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        matches!(
            core.as_slice(),
            [alias] if self.function_pointer_typedefs.get(*alias) == Some(&true)
        )
    }

    // --- W44-CALL-RESULT-UNION-PATH hooks: begin ---
    /// Classify a single member declarator as a single-pointer member (typed
    /// or literal `void *`), or `None` if it is not a single-star non-array
    /// non-qualified pointer.
    fn classify_single_pointer_member(
        &self,
        specifiers: &[&str],
        declarator: &Declarator,
    ) -> Option<crate::call_result_union_path::SinglePointerKind> {
        use crate::call_result_union_path::SinglePointerKind;
        if declarator.array
            || specifiers
                .iter()
                .any(|text| REJECTING_QUALIFIERS.contains(text))
        {
            return None;
        }
        if declarator.stars == 0 {
            if let Some(pointee) = self.pointer_typedef_member_pointee(specifiers)
                && crate::pointer_typedef_member::single_pointer_member(true, true, pointee)
            {
                return Some(SinglePointerKind::Typed);
            }
            return None;
        }
        if declarator.stars != 1 {
            return None;
        }
        if matches!(
            self.classify_specifiers(specifiers, 0),
            DeclaredType::Record(_) | DeclaredType::Scalar
        ) || crate::defined_alias_member::single_pointer_member(
            self.names_defined_object(specifiers),
            true,
            true,
        ) {
            return Some(SinglePointerKind::Typed);
        }
        if specifiers == ["void"] {
            return Some(SinglePointerKind::Void);
        }
        None
    }

    /// Parse a `struct` body that contains at least one inline aggregate
    /// (`struct`/`union`/`enum` `{ ... }`) for aggregate-store-only use.
    fn read_inline_aggregate_record(
        &self,
        body: &[&str],
    ) -> Option<crate::call_result_union_path::InlineAggregateRecord> {
        use crate::call_result_union_path::{InlineAggregateRecord, split_top_level_members};
        if !body.contains(&"{") {
            return None;
        }
        let members = split_top_level_members(body)?;
        let mut plain_pointer_fields = BTreeMap::new();
        let mut inline_unions = BTreeMap::new();
        let mut named_unions = BTreeMap::new();
        let mut top_level_names = BTreeSet::new();
        let mut anonymous_inner_tokens: BTreeSet<&str> = BTreeSet::new();

        for member in members {
            if member.is_empty() {
                continue;
            }
            if let Some(open) = member.iter().position(|t| *t == "{") {
                let close = matching_close(member, open, "{", "}")?;
                let head: Vec<&str> = member[..open]
                    .iter()
                    .copied()
                    .filter(|t| !IGNORED_SPECIFIERS.contains(t))
                    .collect();
                let keyword = match head.as_slice() {
                    [kw] if matches!(*kw, "struct" | "union" | "enum") => *kw,
                    [kw, tag] if matches!(*kw, "struct" | "union" | "enum") && is_name(tag) => *kw,
                    _ => return None,
                };
                let tail = &member[close + 1..];
                let inner = &member[open + 1..close];
                match tail {
                    [] => {
                        // Anonymous inline aggregate: record every identifier
                        // inside so no top-level member can collide with it.
                        for &tok in inner {
                            if is_name(tok) {
                                anonymous_inner_tokens.insert(tok);
                            }
                        }
                    }
                    [name] if is_name(name) => {
                        if !top_level_names.insert((*name).to_owned()) {
                            return None;
                        }
                        if keyword == "union"
                            && let Some(union_info) = self.read_union_body(inner)
                        {
                            inline_unions.insert((*name).to_owned(), union_info);
                        }
                    }
                    _ => return None,
                }
                continue;
            }
            if member.iter().any(|t| matches!(*t, "}" | ":" | "=")) {
                return None;
            }
            if member.iter().any(|t| matches!(*t, "(" | ")")) {
                if function_pointer_declarator(member).is_some() {
                    continue;
                }
                return None;
            }
            let mut groups = member.split(|t| *t == ",");
            let first = groups.next()?;
            let (specifiers, first_decl) = split_declarator(first)?;
            let mut declarators = vec![first_decl];
            for group in groups {
                declarators.push(read_declarator(group)?);
            }
            let qualified = specifiers.iter().any(|t| REJECTING_QUALIFIERS.contains(t));
            let core: Vec<&str> = specifiers
                .iter()
                .copied()
                .filter(|t| !IGNORED_SPECIFIERS.contains(t))
                .collect();
            for declarator in declarators {
                let name = declarator.name.clone()?;
                if !top_level_names.insert(name.clone()) {
                    return None;
                }
                if let Some(kind) = self.classify_single_pointer_member(&specifiers, &declarator) {
                    plain_pointer_fields.insert(name, kind);
                } else if declarator.stars == 0
                    && !declarator.array
                    && !qualified
                    && let ["union", utag] = core.as_slice()
                    && is_name(utag)
                {
                    named_unions.insert(name, (*utag).to_owned());
                }
            }
        }

        // Fail-closed: if any top-level plain pointer name appears inside an
        // anonymous inline aggregate, refuse the whole record.
        if plain_pointer_fields
            .keys()
            .any(|name| anonymous_inner_tokens.contains(name.as_str()))
        {
            return None;
        }

        Some(InlineAggregateRecord {
            plain_pointer_fields,
            inline_unions,
            named_unions,
        })
    }

    /// Parse the body of a `union` (`union [TAG] { ... }`), extracting its
    /// direct single-pointer arms and `struct` arms.
    fn read_union_body(
        &self,
        body: &[&str],
    ) -> Option<crate::call_result_union_path::UnionBodyInfo> {
        use crate::call_result_union_path::{UnionBodyInfo, split_top_level_members};
        let members = split_top_level_members(body)?;
        let mut info = UnionBodyInfo::default();
        let mut seen_arms = BTreeSet::new();

        for member in members {
            if member.is_empty() {
                continue;
            }
            if let Some(open) = member.iter().position(|t| *t == "{") {
                let close = matching_close(member, open, "{", "}")?;
                let head: Vec<&str> = member[..open]
                    .iter()
                    .copied()
                    .filter(|t| !IGNORED_SPECIFIERS.contains(t))
                    .collect();
                let keyword = match head.as_slice() {
                    [kw] if matches!(*kw, "struct" | "union" | "enum") => *kw,
                    [kw, tag] if matches!(*kw, "struct" | "union" | "enum") && is_name(tag) => *kw,
                    _ => return None,
                };
                let tail = &member[close + 1..];
                let inner = &member[open + 1..close];
                if let [arm_name] = tail
                    && is_name(arm_name)
                {
                    if !seen_arms.insert((*arm_name).to_owned()) {
                        return None;
                    }
                    if keyword == "struct"
                        && let Some(struct_arm) = self.read_plain_struct_arm(inner)
                    {
                        info.inline_struct_arms
                            .insert((*arm_name).to_owned(), struct_arm);
                    }
                }
                continue;
            }
            if member.iter().any(|t| matches!(*t, "}" | ":" | "=")) {
                continue;
            }
            if member.iter().any(|t| matches!(*t, "(" | ")")) {
                continue;
            }
            let mut groups = member.split(|t| *t == ",");
            let Some(first) = groups.next() else {
                continue;
            };
            let Some((specifiers, first_decl)) = split_declarator(first) else {
                continue;
            };
            let mut declarators = vec![first_decl];
            let mut ok = true;
            for group in groups {
                if let Some(decl) = read_declarator(group) {
                    declarators.push(decl);
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            let qualified = specifiers.iter().any(|t| REJECTING_QUALIFIERS.contains(t));
            let core: Vec<&str> = specifiers
                .iter()
                .copied()
                .filter(|t| !IGNORED_SPECIFIERS.contains(t))
                .collect();
            for declarator in declarators {
                let Some(name) = declarator.name.clone() else {
                    continue;
                };
                if !seen_arms.insert(name.clone()) {
                    return None;
                }
                if let Some(kind) = self.classify_single_pointer_member(&specifiers, &declarator) {
                    info.direct_pointer_arms.insert(name, kind);
                } else if declarator.stars == 0
                    && !declarator.array
                    && !qualified
                    && let ["struct", stag] = core.as_slice()
                    && is_name(stag)
                {
                    info.named_struct_arms.insert(name, (*stag).to_owned());
                }
            }
        }
        Some(info)
    }

    /// Parse a plain inline `struct` arm inside a union (`struct { ... } err;`).
    /// Refuses nested `{`/`}`, bitfields `:`, `=`, or unparsed `(`/`)`.
    fn read_plain_struct_arm(
        &self,
        body: &[&str],
    ) -> Option<crate::call_result_union_path::StructArmInfo> {
        use crate::call_result_union_path::StructArmInfo;
        if record_body_refusal(body).is_some() {
            return None;
        }
        let mut arm = StructArmInfo::default();
        for member in body.split(|t| *t == ";") {
            if member.is_empty() {
                continue;
            }
            if member.iter().any(|t| matches!(*t, "(" | ")")) {
                if let Some(name) = function_pointer_declarator(member) {
                    arm.all_fields.insert(name.to_owned());
                    continue;
                }
                return None;
            }
            let mut groups = member.split(|t| *t == ",");
            let first = groups.next()?;
            let (specifiers, first_decl) = split_declarator(first)?;
            let mut declarators = vec![first_decl];
            for group in groups {
                declarators.push(read_declarator(group)?);
            }
            for declarator in declarators {
                let name = declarator.name.clone()?;
                if !arm.all_fields.insert(name.clone()) {
                    return None;
                }
                if let Some(kind) = self.classify_single_pointer_member(&specifiers, &declarator) {
                    arm.pointer_fields.insert(name, kind);
                }
            }
        }
        Some(arm)
    }

    pub(crate) fn is_single_struct_definition(&self, tag: &str) -> bool {
        self.records
            .get(tag)
            .is_some_and(|record| !record.union_tag && record.definitions == 1)
    }

    pub(crate) fn has_inline_aggregate_record(&self, tag: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            !record.union_tag && record.definitions == 1 && record.inline_aggregate.is_some()
        })
    }

    pub(crate) fn record_readable_for_aggregate_store(&self, tag: &str) -> bool {
        self.record_definition_is_complete(tag) || self.has_inline_aggregate_record(tag)
    }

    pub(crate) fn inline_aggregate_plain_pointer_field(
        &self,
        tag: &str,
        field: &str,
    ) -> Option<crate::call_result_union_path::SinglePointerKind> {
        let record = self.records.get(tag)?;
        let single_struct_def = !record.union_tag && record.definitions == 1;
        let inline = record.inline_aggregate.as_ref()?;
        let kind = inline.plain_pointer_fields.get(field).copied();
        if crate::call_result_union_path::admits_plain_member_in_inline_union_record(
            single_struct_def,
            true,
            kind.is_some(),
        ) {
            kind
        } else {
            None
        }
    }

    /// All named union members of `struct tag` (both inline `union { ... } u;`
    /// and named `union TAG u;` where `union TAG` has one definition).
    pub(crate) fn struct_union_members(
        &self,
        tag: &str,
    ) -> BTreeMap<String, crate::call_result_union_path::UnionBodyInfo> {
        let mut out = BTreeMap::new();
        let Some(record) = self.records.get(tag) else {
            return out;
        };
        if record.union_tag || record.definitions != 1 {
            return out;
        }
        if record.complete {
            for (member_name, union_tag) in &record.named_union_members {
                if let Some(u_rec) = self.records.get(union_tag)
                    && u_rec.union_tag
                    && u_rec.definitions == 1
                    && let Some(u_body) = &u_rec.union_body
                {
                    out.insert(member_name.clone(), u_body.clone());
                }
            }
        }
        if let Some(inline) = &record.inline_aggregate {
            for (member_name, u_body) in &inline.inline_unions {
                out.insert(member_name.clone(), u_body.clone());
            }
            for (member_name, union_tag) in &inline.named_unions {
                if let Some(u_rec) = self.records.get(union_tag)
                    && u_rec.union_tag
                    && u_rec.definitions == 1
                    && let Some(u_body) = &u_rec.union_body
                {
                    out.insert(member_name.clone(), u_body.clone());
                }
            }
        }
        out
    }
    // --- W44-CALL-RESULT-UNION-PATH hooks: end ---

    // --- W44-CALL-RESULT-INDIRECT-DESTINATION (rule 68b) hook: begin ---
    /// Rule 68b: whether a specifier list the shared classifier left `Opaque`
    /// is one alias that names an object type with no pointer level: its
    /// declarations agree on one it defines (through agreeing aliases), or
    /// each names one struct (a forward and a defining declaration).
    fn names_defined_object(&self, specifiers: &[&str]) -> bool {
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        let [alias] = core.as_slice() else {
            return false;
        };
        self.typedefs.contains_key(*alias)
            && self.classify_specifiers(specifiers, 0) == DeclaredType::Opaque
            && (self.is_non_pointer_object(specifiers, 0)
                || self
                    .struct_alias_heads
                    .get(*alias)
                    .is_some_and(Option::is_some))
    }

    /// Rule 68b: whether `tag`'s single complete non-union definition declares
    /// `field` as one pointer through such an alias.
    pub(crate) fn defined_alias_pointer_field(&self, tag: &str, field: &str) -> bool {
        self.record_definition_is_complete(tag)
            && self
                .records
                .get(tag)
                .is_some_and(|record| record.defined_alias_pointer_fields.contains(field))
    }
    // --- W44-CALL-RESULT-INDIRECT-DESTINATION (rule 68b) hook: end ---

    fn read_enum_constants(&mut self, texts: &[&str]) {
        for index in 0..texts.len() {
            if texts[index] != "enum" {
                continue;
            }
            let open = if texts.get(index + 1) == Some(&"{") {
                index + 1
            } else if texts.get(index + 2) == Some(&"{") {
                index + 2
            } else {
                continue;
            };
            let Some(close) = matching_close(texts, open, "{", "}") else {
                continue;
            };
            let mut expect_name = true;
            let mut depth = 0usize;
            for text in &texts[open + 1..close] {
                match *text {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth = depth.saturating_sub(1),
                    "," if depth == 0 => expect_name = true,
                    name if depth == 0 && expect_name => {
                        if is_name(name) {
                            self.enum_constants.insert(name.to_owned());
                        }
                        expect_name = false;
                    }
                    _ => expect_name = false,
                }
            }
        }
    }

    // --- CG10-INDIRECT-ACCESS-SOLE-RESIDUALS r3 (rule 68) / AG1-POINTER-TYPEDEF-MEMBER hooks: begin ---
    /// Card AG1-POINTER-TYPEDEF-MEMBER: whether `specifiers` is one typedef
    /// name (ignoring `const`/`restrict`) whose agreeing declarations define
    /// an `enum` (`typedef enum [tag] { ... } E;`), directly or through an
    /// agreeing non-pointer typedef chain up to `TYPEDEF_DEPTH_LIMIT`.
    ///
    /// Refuses `volatile`/`_Atomic` anywhere in the chain, disagreeing
    /// declarations, defining `struct`/`union` aliases, pointer/function/array
    /// typedefs, and cycles.
    fn is_defining_enum_alias(&self, specifiers: &[&str], depth: usize) -> bool {
        if depth >= TYPEDEF_DEPTH_LIMIT {
            return false;
        }
        if specifiers
            .iter()
            .any(|text| REJECTING_QUALIFIERS.contains(text))
        {
            return false;
        }
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        let [alias] = core.as_slice() else {
            return false;
        };
        if !is_name(alias) {
            return false;
        }
        match self.typedefs.get(*alias) {
            Some(Some(TypedefTarget::Aggregate(head))) => {
                head == "enum" || head.starts_with("enum ")
            }
            Some(Some(TypedefTarget::Specifiers(target))) => {
                let target = target.iter().map(String::as_str).collect::<Vec<_>>();
                self.is_defining_enum_alias(&target, depth + 1)
            }
            _ => false,
        }
    }

    /// Card **W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS**: chase a single-token
    /// alias through `self.typedefs` (up to `TYPEDEF_DEPTH_LIMIT`) to find an
    /// agreeing single-pointer typedef in `self.pointer_typedefs`, returning its
    /// pointee specifier list and the chain depth consumed.
    ///
    /// Refuses rejecting qualifiers (`volatile`, `_Atomic`) anywhere in the
    /// chain, disagreeing typedefs, non-single-pointer typedefs, and chains
    /// exceeding `TYPEDEF_DEPTH_LIMIT` (including cycles).
    fn resolve_pointer_typedef_target<'a>(
        &'a self,
        specifiers: &[&str],
        ignore_qualifiers: bool,
        depth: usize,
    ) -> Option<(&'a [String], usize)> {
        if depth >= TYPEDEF_DEPTH_LIMIT {
            return None;
        }
        if specifiers
            .iter()
            .any(|text| REJECTING_QUALIFIERS.contains(text))
        {
            return None;
        }
        let core: Vec<&str> = if ignore_qualifiers {
            specifiers
                .iter()
                .copied()
                .filter(|text| !IGNORED_SPECIFIERS.contains(text))
                .collect()
        } else {
            specifiers.to_vec()
        };
        let [alias] = core.as_slice() else {
            return None;
        };
        if !is_name(alias) {
            return None;
        }
        if let Some(Some(target)) = self.pointer_typedefs.get(*alias) {
            return Some((target.as_slice(), depth));
        }
        if let Some(Some(TypedefTarget::Specifiers(next))) = self.typedefs.get(*alias) {
            let next = next.iter().map(String::as_str).collect::<Vec<_>>();
            return self.resolve_pointer_typedef_target(&next, ignore_qualifiers, depth + 1);
        }
        None
    }

    /// Rule 68 / AG1-POINTER-TYPEDEF-MEMBER / W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS:
    /// the pointee class of a member's specifier list that is exactly one name
    /// every typedef declaration of which is `typedef SPEC * A;` with one
    /// `SPEC` (directly or through an agreeing non-pointer typedef chain up to
    /// `TYPEDEF_DEPTH_LIMIT`); `None` when the list is anything else.
    fn pointer_typedef_member_pointee(
        &self,
        specifiers: &[&str],
    ) -> Option<crate::pointer_typedef_member::Pointee> {
        let (target, used_depth) = self.resolve_pointer_typedef_target(specifiers, true, 0)?;
        let target = target.iter().map(String::as_str).collect::<Vec<_>>();
        Some(
            if matches!(
                self.classify_specifiers(&target, used_depth + 1),
                DeclaredType::Record(_) | DeclaredType::Scalar
            ) || self.is_defining_enum_alias(&target, used_depth + 1)
            {
                crate::pointer_typedef_member::Pointee::Resolved
            } else {
                crate::pointer_typedef_member::Pointee::Other
            },
        )
    }

    /// Card **W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS**: the `struct` record
    /// key when a member's specifier list resolves through a pointer-typedef
    /// chain to a single pointer to a `struct` (tagged or anonymous).
    fn pointer_typedef_member_record_tag(&self, specifiers: &[&str]) -> Option<String> {
        let (target, used_depth) = self.resolve_pointer_typedef_target(specifiers, true, 0)?;
        let target = target.iter().map(String::as_str).collect::<Vec<_>>();
        match self.classify_specifiers(&target, used_depth + 1) {
            DeclaredType::Record(tag) => Some(tag),
            _ => None,
        }
    }
    // --- CG10-INDIRECT-ACCESS-SOLE-RESIDUALS r3 (rule 68) / AG1-POINTER-TYPEDEF-MEMBER hooks: end ---

    // --- FQ-22 / K4-TYPEDEF-POINTER-LOCAL-ELEMENT (rule 68a) hook: begin ---
    /// Rule 68a: the scalar element of a formal or block-scope local declared
    /// exactly `A NAME` (the specifier list is the alias alone, no `*`, no
    /// array) where `A` resolves (directly or through agreeing typedef chains
    /// within `TYPEDEF_DEPTH_LIMIT`) to `typedef SPEC * A;` with `SPEC` a
    /// scalar: the element `SPEC * NAME` has. `None` otherwise.
    fn pointer_typedef_formal_element(
        &self,
        specifiers: &[&str],
        declarator: &Declarator,
    ) -> Option<ScalarElement> {
        let plain_formal = declarator.stars == 0
            && declarator.dimensions == 0
            && !declarator.array
            && specifiers.len() == 1;
        let resolved = self.resolve_pointer_typedef_target(specifiers, false, 0);
        let scalar_pointee = resolved.is_some_and(|(target, used_depth)| {
            let target = target.iter().map(String::as_str).collect::<Vec<_>>();
            self.classify_specifiers(&target, used_depth + 1) == DeclaredType::Scalar
        });
        crate::pointer_typedef_formal::formal_scalar_element(
            resolved.is_some(),
            plain_formal,
            scalar_pointee,
        )
        .then_some(ScalarElement::Pointer)
    }

    /// Rule 68a extension (`K4-TYPEDEF-POINTER-LOCAL-ELEMENT` /
    /// `W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS`): the declared type of a
    /// formal or block-scope local declared exactly `A NAME` (the specifier
    /// list is the alias alone, no `*`, no array) where `A` resolves (directly
    /// or through agreeing typedef chains within `TYPEDEF_DEPTH_LIMIT`) to
    /// `typedef SPEC * A;` with `SPEC` resolving to `DeclaredType::Record(tag)`:
    /// `DeclaredType::RecordPointer(tag)`, matching `struct TAG * NAME`.
    /// `None` otherwise (the declaration keeps `DeclaredType::Opaque`).
    fn pointer_typedef_record_pointer(
        &self,
        specifiers: &[&str],
        stars: usize,
        dimensions: usize,
        array: bool,
    ) -> Option<DeclaredType> {
        let plain_decl = stars == 0 && dimensions == 0 && !array && specifiers.len() == 1;
        let resolved = self.resolve_pointer_typedef_target(specifiers, false, 0);
        let record_tag = resolved.and_then(|(target, used_depth)| {
            let target = target.iter().map(String::as_str).collect::<Vec<_>>();
            match self.classify_specifiers(&target, used_depth + 1) {
                DeclaredType::Record(tag) => Some(tag),
                _ => None,
            }
        });
        if crate::pointer_typedef_formal::alias_record_pointer(
            resolved.is_some(),
            plain_decl,
            record_tag.is_some(),
        ) {
            record_tag.map(DeclaredType::RecordPointer)
        } else {
            None
        }
    }
    // --- FQ-22 / K4-TYPEDEF-POINTER-LOCAL-ELEMENT (rule 68a) hook: end ---

    fn classify_specifiers(&self, specifiers: &[&str], depth: usize) -> DeclaredType {
        self.classify_specifiers_noting(specifiers, depth, &mut OpaqueNote::default())
    }

    /// The classifier itself. `note` receives the cause of an `Opaque` answer
    /// and is `()` with the census feature off (card
    /// **BASE-TYPE-READER-CENSUS**); the answers are otherwise exactly those
    /// the wrapper above has always given.
    #[cfg_attr(not(feature = "indirect-census"), allow(unused_variables))]
    fn classify_specifiers_noting(
        &self,
        specifiers: &[&str],
        depth: usize,
        note: &mut OpaqueNote,
    ) -> DeclaredType {
        if specifiers
            .iter()
            .any(|text| REJECTING_QUALIFIERS.contains(text))
        {
            note_opaque!(
                note,
                crate::indirect_census::OpaqueCause::RejectingQualifier
            );
            return DeclaredType::Opaque;
        }
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        match core.as_slice() {
            [] => {
                note_opaque!(note, crate::indirect_census::OpaqueCause::NoSpecifiers);
                DeclaredType::Opaque
            }
            ["struct", tag] if is_name(tag) => DeclaredType::Record((*tag).to_owned()),
            // A union member may overlap a pointer; never admitted.
            ["union", _] | ["union"] => {
                note_opaque!(note, crate::indirect_census::OpaqueCause::UnionSpecifier);
                DeclaredType::Opaque
            }
            ["struct"] => {
                note_opaque!(note, crate::indirect_census::OpaqueCause::BareTagKeyword);
                DeclaredType::Opaque
            }
            ["enum", tag] if is_name(tag) => DeclaredType::Scalar,
            ["enum"] => DeclaredType::Scalar,
            [name] if is_name(name) => {
                if depth >= TYPEDEF_DEPTH_LIMIT {
                    note_opaque!(note, crate::indirect_census::OpaqueCause::TypedefDepthLimit);
                    return DeclaredType::Opaque;
                }
                match self.typedefs.get(*name) {
                    Some(Some(TypedefTarget::Specifiers(target))) => {
                        let target = target.iter().map(String::as_str).collect::<Vec<_>>();
                        self.classify_specifiers_noting(&target, depth + 1, note)
                    }
                    // Card W44-CHAIN-TYPEDEF-ROOT: a defining typedef of a
                    // tagged `struct` (`typedef struct TAG { … } A;`) resolves
                    // to `Record(TAG)`, matching `typedef struct TAG A;` and
                    // direct `struct TAG`. Unions, anonymous aggregates, and
                    // defining enums stay `Opaque` here (fail-closed).
                    Some(Some(TypedefTarget::Aggregate(head))) => {
                        if let Some(tag) = crate::typedef_aggregate_base::struct_tag_of_head(head) {
                            DeclaredType::Record(tag.to_owned())
                        } else {
                            note_opaque!(
                                note,
                                crate::indirect_census::OpaqueCause::TypedefDefinesAggregate(
                                    head.clone()
                                )
                            );
                            DeclaredType::Opaque
                        }
                    }
                    Some(Some(TypedefTarget::AnonymousStruct(key))) => {
                        DeclaredType::Record(key.clone())
                    }
                    Some(None) => {
                        note_opaque!(
                            note,
                            crate::indirect_census::OpaqueCause::TypedefDisagreeing
                        );
                        DeclaredType::Opaque
                    }
                    None => {
                        note_opaque!(
                            note,
                            crate::indirect_census::OpaqueCause::TypedefUnknown((*name).to_owned())
                        );
                        DeclaredType::Opaque
                    }
                }
            }
            rest if rest.iter().all(|text| ARITHMETIC_KEYWORDS.contains(text)) => {
                DeclaredType::Scalar
            }
            _ => {
                note_opaque!(
                    note,
                    crate::indirect_census::OpaqueCause::UnreadableSpecifiers
                );
                DeclaredType::Opaque
            }
        }
    }

    /// A scalar type name with no declarator or expression syntax. Used by
    /// the fixed type-query rule; an array typedef remains opaque here.
    pub(crate) fn scalar_type_name(&self, specifiers: &[&str]) -> bool {
        !specifiers.is_empty()
            && specifiers.iter().all(|text| {
                text.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            })
            && self.classify_specifiers(specifiers, 0) == DeclaredType::Scalar
    }

    /// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: whether `specifiers` names
    /// a non-`volatile`, non-`_Atomic` scalar type (arithmetic, `enum`,
    /// typedef'd scalar, or defining `enum` typedef).
    pub(crate) fn step_scalar_type_name(&self, specifiers: &[&str]) -> bool {
        !specifiers.is_empty()
            && specifiers.iter().all(|text| {
                text.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            })
            && (self.classify_specifiers(specifiers, 0) == DeclaredType::Scalar
                || self.is_defining_enum_alias(specifiers, 0))
    }

    fn declared_type(&self, specifiers: &[&str], stars: usize, array: bool) -> DeclaredType {
        self.declared_type_noting(specifiers, stars, array, &mut OpaqueNote::default())
    }

    /// The declarator-level reader. `note` receives the *innermost* cause of an
    /// `Opaque` answer — a specifier the classifier refused where there is one,
    /// and otherwise the declarator fact (array, pointer depth) that made a
    /// committed specifier list opaque. Card **BASE-TYPE-READER-CENSUS**; the
    /// answers are exactly the wrapper's.
    #[cfg_attr(not(feature = "indirect-census"), allow(unused_variables))]
    fn declared_type_noting(
        &self,
        specifiers: &[&str],
        stars: usize,
        array: bool,
        note: &mut OpaqueNote,
    ) -> DeclaredType {
        if array {
            note_opaque!(note, crate::indirect_census::OpaqueCause::ArrayDeclarator);
            return DeclaredType::Opaque;
        }
        match (self.classify_specifiers_noting(specifiers, 0, note), stars) {
            (DeclaredType::Opaque, 0) => {
                if let Some(record_ptr) =
                    self.pointer_typedef_record_pointer(specifiers, 0, 0, false)
                {
                    *note = OpaqueNote::default();
                    record_ptr
                } else {
                    DeclaredType::Opaque
                }
            }
            (kind, 0) => kind,
            (DeclaredType::Record(tag), 1) => DeclaredType::RecordPointer(tag),
            // The specifier list was refused; `note` already carries that
            // cause, which is the one an arbiter would have to answer.
            (DeclaredType::Opaque, _) => DeclaredType::Opaque,
            (DeclaredType::Scalar, _) => {
                note_opaque!(note, crate::indirect_census::OpaqueCause::PointerToScalar);
                DeclaredType::Opaque
            }
            _ => {
                note_opaque!(
                    note,
                    crate::indirect_census::OpaqueCause::PointerDepthAboveOne
                );
                DeclaredType::Opaque
            }
        }
    }

    /// [`Self::scalar_field`] over a record read with **every** member, as the
    /// reader read records before card FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS:
    /// false for a record read past a function-pointer member.
    pub(crate) fn scalar_field_of_a_fully_read_record(&self, tag: &str, field: &str) -> bool {
        self.scalar_field(tag, field)
            && self
                .records
                .get(tag)
                .is_some_and(|record| !record.function_pointer_members)
    }

    pub(crate) fn scalar_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            record.complete
                && !record.union_tag
                && record.definitions == 1
                && record.scalar_fields.contains(field)
        })
    }

    /// Card **W43-COLLECTION-LOOP-SHAPES**: the integer class of `field` in
    /// `tag`'s single complete non-union definition, when `field` is an
    /// unqualified non-array integer member.
    pub(crate) fn integer_field(&self, tag: &str, field: &str) -> Option<IntegerClass> {
        self.records
            .get(tag)
            .filter(|record| record.complete && !record.union_tag && record.definitions == 1)
            .and_then(|record| record.integer_fields.get(field).copied())
    }

    /// Whether `tag`'s single complete non-union definition declares `field` as
    /// a scalar or as a pointer with no array modifier and no rejecting
    /// qualifier. Reading such a member yields a value, never an aggregate.
    /// Whether `name` is an enumeration constant of this translation unit.
    pub(crate) fn is_enum_constant(&self, name: &str) -> bool {
        self.enum_constants.contains(name)
    }

    pub(crate) fn borrowable_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            record.complete
                && !record.union_tag
                && record.definitions == 1
                && record.borrowable_fields.contains(field)
        })
    }

    /// Card **AG3-FUNCTION-POINTER-MEMBER-TEST**: whether `tag`'s single
    /// complete non-union definition declares `field` as an unqualified
    /// function-pointer member (direct declarator or unqualified
    /// function-pointer typedef). Disjoint from every value/store class; read
    /// only as a truth/NULL test in a controlling expression.
    pub(crate) fn function_pointer_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            record.complete
                && !record.union_tag
                && record.definitions == 1
                && record.function_pointer_fields.contains(field)
        })
    }

    /// The record tag `tag`'s member `field` points at, when that member is
    /// declared *exactly* `struct POINTEE *` in `tag`'s single complete
    /// non-union definition. `None` for every other member, so a bounded access
    /// chain can be continued only through a member this reader fully typed.
    ///
    /// The pointee record itself is **not** checked here: the chain walker
    /// re-enters this model at the next link, so an incomplete, ambiguous or
    /// `union` pointee refuses there.
    /// Whether `tag` has exactly one definition in this translation unit, it
    /// is a `struct` rather than a `union`, and every one of its member
    /// declarations was read.
    pub(crate) fn record_definition_is_complete(&self, tag: &str) -> bool {
        self.records
            .get(tag)
            .is_some_and(|record| record.complete && !record.union_tag && record.definitions == 1)
    }

    /// Card **W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED**: per-member
    /// classification of `field` in `tag`'s single non-`union` `struct`
    /// definition for [`crate::legacy_sub_object_store`].
    ///
    /// Returns [`SubObjectMemberClass::Unreadable`] for unions, ambiguous
    /// definitions, missing definitions, unreadable sibling members, and
    /// fields colliding with anonymous inline aggregates.
    pub(crate) fn sub_object_store_member_class(
        &self,
        tag: &str,
        field: &str,
    ) -> SubObjectMemberClass {
        self.records
            .get(tag)
            .filter(|record| !record.union_tag && record.definitions == 1)
            .and_then(|record| record.sub_object_store_members.as_ref())
            .and_then(|members| members.get(field).copied())
            .unwrap_or(SubObjectMemberClass::Unreadable)
    }

    /// Whether `tag`'s single complete non-union definition declares `field`
    /// with exactly one `*` over a specifier list this reader resolved. Such a
    /// member holds exactly one pointer value.
    pub(crate) fn single_pointer_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            record.complete
                && !record.union_tag
                && record.definitions == 1
                && record.single_pointer_fields.contains(field)
        })
    }

    /// Whether `tag`'s single complete non-union definition declares `field`
    /// **exactly** `void * field` (card ALIAS-AGGREGATE).
    ///
    /// Such a member holds one pointer value, so a *store* into it replaces
    /// exactly one identity and the aggregate-store rule may link it. It is
    /// never readable back: `void *` names no pointee, so nothing can match it
    /// against a callee's declared parameter type, and
    /// [`crate::aggregate_store::bound_read_actuals`] refuses it explicitly.
    pub(crate) fn void_pointer_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            record.complete
                && !record.union_tag
                && record.definitions == 1
                && record.void_pointer_fields.contains(field)
        })
    }

    /// Whether `tag`'s single complete non-union definition declares `field`
    /// with **no** `*`, no array modifier and no rejecting qualifier, over a
    /// specifier list this reader resolved. Taking the address of such a member
    /// yields a pointer into storage that C's object model keeps disjoint from
    /// every other member of the same `struct`, so no member this projection
    /// links can be reached through it (card O04-B09B10).
    pub(crate) fn addressable_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            record.complete
                && !record.union_tag
                && record.definitions == 1
                && record.non_pointer_fields.contains(field)
        })
    }

    /// Card **W45-SUB-OBJECT-STORES** & **W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED**:
    /// the `struct` tag (or anonymous struct key `@anon:<T>`) a specifier list
    /// names, read through this unit's typedefs, including a typedef that
    /// itself defines `struct TAG { … }` or `struct { … }` (which
    /// [`Self::classify_specifiers`] may answer `Opaque`). A side reading
    /// consulted only by `legacy_c::sub_object_store`: no [`DeclaredType`]
    /// answer changes. `volatile`/`_Atomic`, `union`, and every typedef this
    /// reader does not resolve answer `None`.
    pub(crate) fn record_tag(&self, specifiers: &[&str]) -> Option<String> {
        self.record_tag_with_const_at(specifiers, 0)
            .map(|(tag, _)| tag)
    }

    /// Like [`Self::record_tag`], also reporting whether `const` appeared on
    /// the specifier list or any typedef target along the resolution chain.
    pub(crate) fn record_tag_with_const(&self, specifiers: &[&str]) -> Option<(String, bool)> {
        self.record_tag_with_const_at(specifiers, 0)
    }

    fn record_tag_with_const_at(
        &self,
        specifiers: &[&str],
        depth: usize,
    ) -> Option<(String, bool)> {
        if depth >= TYPEDEF_DEPTH_LIMIT
            || specifiers
                .iter()
                .any(|text| REJECTING_QUALIFIERS.contains(text) || *text == "typedef")
        {
            return None;
        }
        let has_const = specifiers.contains(&"const");
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        match core.as_slice() {
            ["struct", tag] if is_name(tag) => Some(((*tag).to_owned(), has_const)),
            [name] if is_name(name) => match self.typedefs.get(*name)? {
                Some(TypedefTarget::Specifiers(target)) => {
                    let target = target.iter().map(String::as_str).collect::<Vec<_>>();
                    let (tag, inner_const) = self.record_tag_with_const_at(&target, depth + 1)?;
                    Some((tag, has_const || inner_const))
                }
                Some(TypedefTarget::Aggregate(head)) => {
                    match head.split(' ').collect::<Vec<_>>()[..] {
                        ["struct", tag] if is_name(tag) => Some((tag.to_owned(), has_const)),
                        _ => None,
                    }
                }
                Some(TypedefTarget::AnonymousStruct(key)) => Some((key.clone(), has_const)),
                None => None,
            },
            _ => None,
        }
    }

    /// Card **W45-SUB-OBJECT-STORE-ROOT-UNRESOLVED**: resolve a specifier list
    /// naming a single-pointer typedef to a `struct` (directly or through
    /// agreeing non-pointer typedef aliases up to `TYPEDEF_DEPTH_LIMIT`).
    ///
    /// Returns `Some((record_key, const_pointee))` when the specifier list
    /// resolves to either:
    /// - an agreeing single-pointer typedef (`typedef SPEC * A;`) whose `SPEC`
    ///   resolves via [`Self::record_tag_with_const_at`] to a `struct` tag or
    ///   anonymous struct key, or
    /// - an agreeing defining single-pointer struct typedef
    ///   (`typedef [const] struct [TAG] { … } * A;`).
    ///
    /// Unions, disagreeing redeclarations, double-pointer typedefs,
    /// `volatile`/`_Atomic` specifiers, and chains exceeding
    /// `TYPEDEF_DEPTH_LIMIT` all answer `None`.
    pub(crate) fn record_pointer_typedef_tag(&self, specifiers: &[&str]) -> Option<(String, bool)> {
        self.record_pointer_typedef_tag_at(specifiers, 0)
    }

    fn record_pointer_typedef_tag_at(
        &self,
        specifiers: &[&str],
        depth: usize,
    ) -> Option<(String, bool)> {
        if depth >= TYPEDEF_DEPTH_LIMIT
            || specifiers
                .iter()
                .any(|text| REJECTING_QUALIFIERS.contains(text) || *text == "typedef")
        {
            return None;
        }
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        let [alias] = core.as_slice() else {
            return None;
        };
        if !is_name(alias) {
            return None;
        }
        if let Some(Some((key, const_pointee))) = self.defining_struct_pointer_typedefs.get(*alias)
        {
            return Some((key.clone(), *const_pointee));
        }
        if let Some(Some(target)) = self.pointer_typedefs.get(*alias) {
            let target = target.iter().map(String::as_str).collect::<Vec<_>>();
            return self.record_tag_with_const_at(&target, depth + 1);
        }
        if let Some(Some(TypedefTarget::Specifiers(next))) = self.typedefs.get(*alias) {
            let next = next.iter().map(String::as_str).collect::<Vec<_>>();
            return self.record_pointer_typedef_tag_at(&next, depth + 1);
        }
        None
    }

    pub(crate) fn record_pointer_field(&self, tag: &str, field: &str) -> Option<&str> {
        self.records
            .get(tag)
            .filter(|record| record.complete && !record.union_tag && record.definitions == 1)
            .and_then(|record| record.record_pointer_fields.get(field))
            .map(String::as_str)
    }

    /// Card **W44-CHAIN-NESTED-AGGREGATE**: the record tag of `tag`'s embedded
    /// `struct` member `field`, when `tag` has a single complete non-union
    /// definition and `field` is declared with no `*`, no array modifier, and
    /// no rejecting qualifier as a `struct` (directly or through an agreeing
    /// struct typedef).
    ///
    /// The embedded record itself is **not** checked here: the chain walker
    /// re-enters this model at the next step, so an incomplete, ambiguous, or
    /// `union` embedded record refuses there.
    pub(crate) fn record_field(&self, tag: &str, field: &str) -> Option<&str> {
        self.records
            .get(tag)
            .filter(|record| record.complete && !record.union_tag && record.definitions == 1)
            .and_then(|record| record.record_fields.get(field))
            .map(String::as_str)
    }

    /// Card **W44-CHAIN-SUBSCRIPT**: the element struct tag of `tag`'s
    /// fixed-size, single-dimension, unqualified embedded record-array member
    /// `field` (`struct T field[N]` or agreeing struct typedef `T_t field[N]`).
    /// The element record itself is checked by the chain walker on re-entry.
    pub(crate) fn record_array_field(&self, tag: &str, field: &str) -> Option<&str> {
        self.records
            .get(tag)
            .filter(|record| record.complete && !record.union_tag && record.definitions == 1)
            .and_then(|record| record.record_array_fields.get(field))
            .map(String::as_str)
    }

    /// Card **W44-CHAIN-SUBSCRIPT**: the pointee struct tag of `tag`'s
    /// fixed-size, single-dimension, unqualified record-pointer-array member
    /// `field` (`struct T *field[N]` or `T_t *field[N]`).
    pub(crate) fn record_pointer_array_field(&self, tag: &str, field: &str) -> Option<&str> {
        self.records
            .get(tag)
            .filter(|record| record.complete && !record.union_tag && record.definitions == 1)
            .and_then(|record| record.record_pointer_array_fields.get(field))
            .map(String::as_str)
    }

    /// Card **W44-CHAIN-SUBSCRIPT**: whether `tag`'s single complete non-union
    /// definition declares `field` as a fixed-size, single-dimension,
    /// unqualified scalar array member (`int field[N]`, `char field[N]`, etc.).
    pub(crate) fn scalar_array_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            record.complete
                && !record.union_tag
                && record.definitions == 1
                && record.scalar_array_fields.contains(field)
        })
    }

    /// Card **W44-CHAIN-INCOMPLETE-RECORD**: whether `tag` has exactly one
    /// definition in this translation unit, is a `struct` (never a `union`),
    /// and either every member was read (`complete`) or its only unreadable
    /// siblings are bitfields, function-pointer declarators, or inline
    /// aggregates (`chain_members.is_some()`).
    ///
    /// Shared [`Self::record_definition_is_complete`] is unchanged so existing
    /// consumers keep their exact answers.
    pub(crate) fn record_definition_is_chain_readable(&self, tag: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            !record.union_tag
                && record.definitions == 1
                && (record.complete || record.chain_members.is_some())
        })
    }

    pub(crate) fn chain_scalar_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            !record.union_tag
                && record.definitions == 1
                && if record.complete {
                    record.scalar_fields.contains(field)
                } else {
                    record
                        .chain_members
                        .as_ref()
                        .is_some_and(|m| m.scalar_fields.contains(field))
                }
        })
    }

    pub(crate) fn chain_borrowable_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            !record.union_tag
                && record.definitions == 1
                && if record.complete {
                    record.borrowable_fields.contains(field)
                } else {
                    record
                        .chain_members
                        .as_ref()
                        .is_some_and(|m| m.borrowable_fields.contains(field))
                }
        })
    }

    pub(crate) fn chain_record_pointer_field(&self, tag: &str, field: &str) -> Option<&str> {
        let record = self
            .records
            .get(tag)
            .filter(|record| !record.union_tag && record.definitions == 1)?;
        if record.complete {
            record.record_pointer_fields.get(field).map(String::as_str)
        } else {
            record
                .chain_members
                .as_ref()
                .and_then(|m| m.record_pointer_fields.get(field))
                .map(String::as_str)
        }
    }

    pub(crate) fn chain_record_field(&self, tag: &str, field: &str) -> Option<&str> {
        let record = self
            .records
            .get(tag)
            .filter(|record| !record.union_tag && record.definitions == 1)?;
        if record.complete {
            record.record_fields.get(field).map(String::as_str)
        } else {
            record
                .chain_members
                .as_ref()
                .and_then(|m| m.record_fields.get(field))
                .map(String::as_str)
        }
    }

    pub(crate) fn chain_record_array_field(&self, tag: &str, field: &str) -> Option<&str> {
        let record = self
            .records
            .get(tag)
            .filter(|record| !record.union_tag && record.definitions == 1)?;
        if record.complete {
            record.record_array_fields.get(field).map(String::as_str)
        } else {
            record
                .chain_members
                .as_ref()
                .and_then(|m| m.record_array_fields.get(field))
                .map(String::as_str)
        }
    }

    pub(crate) fn chain_record_pointer_array_field(&self, tag: &str, field: &str) -> Option<&str> {
        let record = self
            .records
            .get(tag)
            .filter(|record| !record.union_tag && record.definitions == 1)?;
        if record.complete {
            record
                .record_pointer_array_fields
                .get(field)
                .map(String::as_str)
        } else {
            record
                .chain_members
                .as_ref()
                .and_then(|m| m.record_pointer_array_fields.get(field))
                .map(String::as_str)
        }
    }

    pub(crate) fn chain_scalar_array_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            !record.union_tag
                && record.definitions == 1
                && if record.complete {
                    record.scalar_array_fields.contains(field)
                } else {
                    record
                        .chain_members
                        .as_ref()
                        .is_some_and(|m| m.scalar_array_fields.contains(field))
                }
        })
    }

    pub(crate) fn chain_single_pointer_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            !record.union_tag
                && record.definitions == 1
                && if record.complete {
                    record.single_pointer_fields.contains(field)
                } else {
                    record
                        .chain_members
                        .as_ref()
                        .is_some_and(|m| m.single_pointer_fields.contains(field))
                }
        })
    }

    pub(crate) fn chain_void_pointer_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            !record.union_tag
                && record.definitions == 1
                && if record.complete {
                    record.void_pointer_fields.contains(field)
                } else {
                    record
                        .chain_members
                        .as_ref()
                        .is_some_and(|m| m.void_pointer_fields.contains(field))
                }
        })
    }

    /// Card **W44-CALL-ARGUMENT-UNTYPED-ACTUAL**: whether `tag` is a
    /// single-definition, non-`union`, chain-readable `struct` and `field` is
    /// a clean non-`volatile`, non-`_Atomic` non-pointer member (scalar,
    /// record, defining-aggregate typedef, or fixed-size 1D scalar/struct
    /// array). Bitfields, function pointers, inline aggregates,
    /// anonymous-union arms, pointer members, pointer arrays, and colliding
    /// names are excluded. Shared [`Self::record_definition_is_complete`] and
    /// [`Self::addressable_field`] are unchanged.
    pub(crate) fn chain_addressable_field(&self, tag: &str, field: &str) -> bool {
        self.records.get(tag).is_some_and(|record| {
            !record.union_tag
                && record.definitions == 1
                && if record.complete {
                    record.non_pointer_fields.contains(field)
                        || record.scalar_array_fields.contains(field)
                        || record.record_array_fields.contains_key(field)
                } else {
                    record.chain_members.as_ref().is_some_and(|m| {
                        m.non_pointer_fields.contains(field)
                            || m.scalar_array_fields.contains(field)
                            || m.record_array_fields.contains_key(field)
                    })
                }
        })
    }
}

#[derive(Clone, Debug, Default)]
struct Declarator {
    name: Option<String>,
    stars: usize,
    array: bool,
    /// Card **W44-CHAIN-SUBSCRIPT**: whether every `[ ... ]` group in this
    /// declarator carried a non-empty bound (excludes flexible array members
    /// `m[]` from struct array-field tables).
    fixed_array: bool,
    /// Card **W43-INDIRECT-ACCESS-GENERAL**: how many trailing `[ … ]` groups
    /// the declarator carries. Read only by [`scalar_element`].
    dimensions: usize,
}

/// Card **W43-RETURN-ACCESS-OPERANDS**: pointer qualifiers that may follow `*`
/// in a C pointer declarator (`const T * const p`, `T * restrict p`, etc.)
/// without introducing side-effecting access semantics. `volatile` and
/// `_Atomic` are deliberately absent so `* volatile p` and `* _Atomic p` stay
/// refused fail-closed. Mirrors `QCore.ReturnAccessOperands.admittedPointerQualifier`.
const ADMITTED_POINTER_QUALIFIERS: &[&str] = &["const", "restrict", "__restrict", "__restrict__"];

fn is_admitted_pointer_qualifier(token: &str) -> bool {
    ADMITTED_POINTER_QUALIFIERS.contains(&token)
}

/// Parse a declarator suffix from the right of `group`, returning the leading
/// unconsumed slice (the declaration specifiers for the first declarator, or
/// empty for a subsequent comma-separated declarator) together with the parsed
/// [`Declarator`].
///
/// Card **W43-RETURN-ACCESS-OPERANDS**: accepts top-level pointer qualifiers
/// (`const`, `restrict`, `__restrict`, `__restrict__`) after `*` (for example
/// `const struct item * const p`, `struct item * const p`, or abstract
/// `const struct item * const`), while leaving `volatile` and `_Atomic`
/// unconsumed so they remain rejected fail-closed.
fn read_declarator_prefix<'s, 'a>(group: &'s [&'a str]) -> Option<(&'s [&'a str], Declarator)> {
    let mut rest = group;
    let mut array = false;
    let mut fixed_array = true;
    let mut dimensions = 0usize;
    while rest.last() == Some(&"]") {
        let open = rest.iter().rposition(|text| *text == "[")?;
        if open + 1 == rest.len() - 1 {
            fixed_array = false;
        }
        rest = &rest[..open];
        array = true;
        dimensions += 1;
    }
    if rest.is_empty() {
        return None;
    }
    let mut declarator = Declarator {
        array,
        fixed_array: array && fixed_array,
        dimensions,
        ..Declarator::default()
    };
    let last = *rest.last()?;
    if is_name(last) {
        // `struct tag` with no declarator names the tag, not a member.
        if matches!(
            rest.get(rest.len().wrapping_sub(2)),
            Some(&"struct") | Some(&"union") | Some(&"enum")
        ) {
            return Some((rest, declarator));
        }
        declarator.name = Some(last.to_owned());
        rest = &rest[..rest.len() - 1];
    }
    // Peel `* [const|restrict|__restrict|__restrict__]*` groups from the right.
    // Only consume trailing pointer qualifiers when a `*` actually precedes
    // them, so specifier qualifiers like `int const x` remain in `rest`.
    loop {
        let mut before_quals = rest;
        while before_quals
            .last()
            .is_some_and(|text| is_admitted_pointer_qualifier(text))
        {
            before_quals = &before_quals[..before_quals.len() - 1];
        }
        if before_quals.last() == Some(&"*") {
            declarator.stars += 1;
            rest = &before_quals[..before_quals.len() - 1];
        } else {
            break;
        }
    }
    Some((rest, declarator))
}

/// Split one declaration group into its specifiers and its first declarator.
fn split_declarator<'a>(group: &[&'a str]) -> Option<(Vec<&'a str>, Declarator)> {
    let (rest, declarator) = read_declarator_prefix(group)?;
    Some((rest.to_vec(), declarator))
}

/// Read one declarator suffix (after `,`): trailing array brackets, a name,
/// and the stars (with optional admitted pointer qualifiers) that precede it.
/// Any unconsumed prefix (such as `* volatile b` or `* _Atomic b`) refuses
/// fail-closed.
fn read_declarator(group: &[&str]) -> Option<Declarator> {
    let (rest, declarator) = read_declarator_prefix(group)?;
    if !rest.is_empty() {
        return None;
    }
    Some(declarator)
}

/// The index of the `;` that ends the construct starting at `start`, or the
/// index at which an unmatched closing token ends it.
pub(crate) fn statement_end(texts: &[&str], start: usize) -> Option<usize> {
    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    let mut braces = 0usize;
    for (offset, text) in texts.iter().enumerate().skip(start) {
        if offset - start > DECLARATION_SCAN_LIMIT {
            return None;
        }
        match *text {
            "(" => parentheses += 1,
            "[" => brackets += 1,
            "{" => braces += 1,
            ")" => {
                if parentheses == 0 {
                    return Some(offset);
                }
                parentheses -= 1;
            }
            "]" => {
                if brackets == 0 {
                    return Some(offset);
                }
                brackets -= 1;
            }
            "}" => {
                if braces == 0 {
                    return Some(offset);
                }
                braces -= 1;
            }
            ";" if parentheses == 0 && brackets == 0 && braces == 0 => return Some(offset),
            _ => {}
        }
    }
    None
}

/// Whether the tokens at `start` could begin a declaration. Every C
/// declaration that *names* a variable matches this shape, which is what lets
/// an unreadable declaration refuse the whole function instead of silently
/// leaving a shadowed name typed by an outer declaration.
pub(crate) fn is_declaration_candidate(texts: &[&str], start: usize) -> bool {
    // Card K2-NO-TYPED-ACCESS (rule 79): `NAME * sizeof` begins no
    // declaration (a declarator identifier is never a keyword).
    if crate::type_query_positions::product_run(texts, start) {
        return false;
    }
    let Some(first) = texts.get(start) else {
        return false;
    };
    if RESERVED_WORDS.contains(first) {
        return matches!(
            *first,
            "struct"
                | "union"
                | "enum"
                | "const"
                | "volatile"
                | "restrict"
                | "__restrict"
                | "__restrict__"
                | "static"
                | "register"
                | "extern"
                | "auto"
                | "inline"
                | "_Atomic"
                | "_Thread_local"
                | "char"
                | "short"
                | "int"
                | "long"
                | "signed"
                | "unsigned"
                | "float"
                | "double"
                | "void"
                | "_Bool"
                | "_Complex"
                | "_Imaginary"
        );
    }
    if !is_name(first) {
        return false;
    }
    matches!(texts.get(start + 1), Some(next) if is_name(next) || *next == "*")
}

impl FunctionTypes {
    /// Read the declared types of one function's formals and locals.
    ///
    /// `parameters` is the token slice between the definition's parentheses and
    /// `body` the slice between its braces. Any declaration this reader cannot
    /// read refuses the whole function.
    pub(crate) fn read(
        model: &TypedAccessModel,
        parameters: &[&str],
        body: &[&str],
        protected_formals: &BTreeSet<String>,
    ) -> Self {
        let bound = bound_names(body, protected_formals);
        let function_pointer_formals = parameters.contains(&"(");
        let step_vars = read_step_vars(model, parameters, body);
        let mut variables = BTreeMap::new();
        let mut elements = BTreeMap::new();
        let mut record_arrays = BTreeMap::new();
        let mut pointed = PointedNames::new();
        let mut census = DeclCensus::default();
        if !read_parameters(
            model,
            parameters,
            &mut variables,
            &mut elements,
            &mut record_arrays,
            &mut pointed,
            &mut census,
        ) {
            return Self::build(
                None,
                bound,
                BTreeMap::new(),
                BTreeMap::new(),
                false,
                step_vars,
                census,
            );
        }
        if !read_locals(
            model,
            body,
            &mut variables,
            &mut elements,
            &mut record_arrays,
            &mut pointed,
            &mut census,
        ) {
            return Self::build(
                None,
                bound,
                BTreeMap::new(),
                BTreeMap::new(),
                false,
                step_vars,
                census,
            );
        }
        Self {
            pointed,
            ..Self::build(
                Some(variables),
                bound,
                elements,
                record_arrays,
                function_pointer_formals,
                step_vars,
                census,
            )
        }
    }

    /// Assemble one reading. Split out so the census sink is carried in exactly
    /// one place and the three exits above stay identical with the feature off.
    #[cfg_attr(not(feature = "indirect-census"), allow(unused_variables))]
    fn build(
        variables: Option<BTreeMap<String, DeclaredType>>,
        bound: BTreeSet<String>,
        elements: BTreeMap<String, Option<ScalarElement>>,
        record_arrays: BTreeMap<String, Option<RecordArrayKind>>,
        function_pointer_formals: bool,
        step_vars: BTreeMap<String, StepVarClass>,
        census: DeclCensus,
    ) -> Self {
        Self {
            variables,
            bound,
            elements,
            record_arrays,
            function_pointer_formals,
            pointed: PointedNames::new(),
            step_vars,
            #[cfg(feature = "indirect-census")]
            census,
        }
    }

    fn declared(&self, name: &str) -> Option<&DeclaredType> {
        self.variables.as_ref()?.get(name)
    }

    /// The declared type of one name, or `None` when the reader refused this
    /// function's declarations or does not know the name.
    pub(crate) fn declared_type(&self, name: &str) -> Option<&DeclaredType> {
        self.declared(name)
    }

    /// Card **W43-INDIRECT-ACCESS-GENERAL**: what one level of indirection
    /// through `name` designates, when it is a scalar object: `name` is
    /// declared exactly once (per answer) as `SCALAR * name` or
    /// `SCALAR name [ N ]`. `None` when the reader refused this function, the
    /// name is undeclared, or any declaration of it answers otherwise.
    pub(crate) fn scalar_element(&self, name: &str) -> Option<ScalarElement> {
        self.variables.as_ref()?;
        self.elements.get(name).copied().flatten()
    }

    /// Card **W44-CHAIN-SUBSCRIPT**: the record-array declaration of `name`,
    /// when `name` is declared consistently as a single-dimension unqualified
    /// array of a named `struct` (`struct T name[N]` or `T_t name[N]`).
    pub(crate) fn record_array_element(&self, name: &str) -> Option<&RecordArrayKind> {
        self.variables.as_ref()?;
        self.record_arrays.get(name)?.as_ref()
    }

    /// Whether `name` is a declared scalar variable of this function.
    pub(crate) fn declared_is_scalar(&self, name: &str) -> bool {
        self.declared(name) == Some(&DeclaredType::Scalar)
    }

    /// Card **W43-INDEX-TRAVERSAL**: what kind of single-level pointer object
    /// `name` is, when the reader committed to one: `SCALAR * name`,
    /// `SCALAR name [ N ]` or `struct T * name`. `None` for every other
    /// declaration, an undeclared name and an unreadable function.
    pub(crate) fn pointer_kind(&self, name: &str) -> Option<PointerKind> {
        match self.scalar_element(name) {
            Some(ScalarElement::Pointer) => return Some(PointerKind::Scalar),
            Some(ScalarElement::Array) => return Some(PointerKind::Array),
            None => {}
        }
        matches!(self.declared(name), Some(DeclaredType::RecordPointer(_)))
            .then_some(PointerKind::Record)
    }

    /// Card **W43-INDEX-TRAVERSAL**: every name this function declares as a
    /// scalar, and every name it declares as a single-level pointer object
    /// ([`Self::pointer_kind`]). Both empty when the reader refused the
    /// function, so no transfer rule keyed on them can fire there.
    pub(crate) fn traversal_names(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        let Some(variables) = self.variables.as_ref() else {
            return (BTreeSet::new(), BTreeSet::new());
        };
        let scalars = variables
            .iter()
            .filter(|(_, declared)| **declared == DeclaredType::Scalar)
            .map(|(name, _)| name.clone())
            .collect();
        let pointers = variables
            .keys()
            .chain(self.elements.keys())
            .filter(|name| self.pointer_kind(name).is_some())
            .cloned()
            .collect();
        (scalars, pointers)
    }

    /// Whether every declaration of this function was read. When false, no
    /// typed rule may admit anything in it.
    pub(crate) fn is_readable(&self) -> bool {
        self.variables.is_some()
    }

    /// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: whether `name` is cleanly
    /// declared as a non-`volatile`, non-`_Atomic` scalar (arithmetic, `enum`,
    /// typedef'd scalar, or defining `enum` typedef) in this function, even
    /// when an unrelated sibling declaration made [`Self::is_readable`] false.
    pub(crate) fn step_is_scalar(&self, name: &str) -> bool {
        self.step_vars.get(name) == Some(&StepVarClass::Scalar)
    }

    /// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: what kind of single-level
    /// pointer object `name` is cleanly declared as in this function, even
    /// when an unrelated sibling declaration made [`Self::is_readable`] false.
    /// `void *`, multi-star pointers, `volatile`/`_Atomic` pointers, unions,
    /// and conflicting/unreadable declarations always return `None`.
    pub(crate) fn step_pointer_kind(&self, name: &str) -> Option<PointerKind> {
        match self.step_vars.get(name) {
            Some(StepVarClass::ScalarPointer) => Some(PointerKind::Scalar),
            Some(StepVarClass::RecordPointer) => Some(PointerKind::Record),
            Some(StepVarClass::ScalarArray) => Some(PointerKind::Array),
            _ => None,
        }
    }

    /// Whether this function may bind `name` to a resource identity.
    ///
    /// The over-approximation [`bound_names`] computes, read out so that a rule
    /// living in another module can require C02's premise 8 — a base a body may
    /// bind can hold a released, escaped or reallocated identity, and a read
    /// through it is not something any of these rules may neutralize. Card
    /// REACH-GATE reads it for the access chains it admits in an expression
    /// position; every link of such a chain hangs off a base this answers
    /// `false` for.
    pub(crate) fn may_bind(&self, name: &str) -> bool {
        self.bound.contains(name)
    }

    /// Card **MAY-ALIAS-TYPEDEF-RECORD** (rule 5f): the records each declared
    /// name may point to, however its type is spelled. Used only by
    /// [`crate::may_alias`]. Empty when the reader refused this function's
    /// declarations, so no pair of names is related there.
    pub(crate) fn pointed_records(&self) -> &PointedNames {
        &self.pointed
    }

    /// Every name this function declares as exactly `struct TAG *`, paired with
    /// `TAG`.
    ///
    /// Empty when the reader refused this function's declarations. A name
    /// whose type this reader will not commit to is absent. For the rules that
    /// admit by it; the may-alias relation reads [`Self::pointed_records`].
    pub(crate) fn record_pointer_names(&self) -> Vec<(&str, &str)> {
        self.variables
            .as_ref()
            .into_iter()
            .flatten()
            .filter_map(|(name, declared)| match declared {
                DeclaredType::RecordPointer(tag) => Some((name.as_str(), tag.as_str())),
                _ => None,
            })
            .collect()
    }
}

/// Compound-assignment operators, tokenized one character at a time. `==`,
/// `!=`, `<=` and `>=` are deliberately absent: a comparison does not write.
const COMPOUND_ASSIGNMENT_OPERATORS: &[&str] = &["+", "-", "*", "/", "%", "&", "|", "^"];

/// Whether the name at `index` is written, incremented or address-taken there.
fn is_written_at(body: &[&str], index: usize) -> bool {
    let next = body.get(index + 1).copied();
    let after = body.get(index + 2).copied();
    // `x = …`, but not `x == …`.
    if next == Some("=") && after != Some("=") {
        return true;
    }
    // `x += …` and its siblings.
    if next.is_some_and(|operator| COMPOUND_ASSIGNMENT_OPERATORS.contains(&operator))
        && after == Some("=")
        && next != Some("+")
        && next != Some("-")
    {
        return true;
    }
    // `x++`, `x--`, and `x += 1` / `x -= 1` share their first two tokens with
    // the increment forms, so both are treated as writes.
    if matches!(
        (next, after),
        (Some("+"), Some("+")) | (Some("-"), Some("-"))
    ) || (matches!(next, Some("+") | Some("-")) && after == Some("="))
    {
        return true;
    }
    // `x <<= …` and `x >>= …`.
    if matches!(
        (next, after),
        (Some("<"), Some("<")) | (Some(">"), Some(">"))
    ) && body.get(index + 3).copied() == Some("=")
    {
        return true;
    }
    // `++x`, `--x`, `&x`.
    let previous = index.checked_sub(1).and_then(|at| body.get(at)).copied();
    let before = index.checked_sub(2).and_then(|at| body.get(at)).copied();
    // Rule 74e: an odd run of `&` (`p && x` takes no address).
    (crate::ampersand_runs::ends_in_address(body, index)
        // K6-DIRECT-POSITION-ACCESS hook (rule 81): `( & p -> q ) -> f` is
        // `p -> q . f`, which takes no address of `p`.
        && !crate::address_arrow_place::dereferenced_address_group(body, index - 1))
        // End K6-DIRECT-POSITION-ACCESS hook (rule 81).
        || matches!(
            (before, previous),
            (Some("+"), Some("+")) | (Some("-"), Some("-"))
        )
}

/// Over-approximate the names this function may bind to a resource identity.
///
/// A name is bound when it is written (`x = …`, `x op= …`, `x++`, `--x`), when
/// its address is taken, or when it appears anywhere in a call's argument list,
/// since a contracted call can release, consume or reallocate through it. A
/// formal the projection already protects is bound at entry. This is a syntactic
/// over-approximation on purpose: naming too many bases only rejects more.
pub(crate) fn bound_names(body: &[&str], protected_formals: &BTreeSet<String>) -> BTreeSet<String> {
    // Card CG15-STORAGE-DURATION-AND-VOLATILE (rule 11h): a static-duration
    // declaration's initialization is no write of the body.
    let masked = crate::storage_duration::mask_static_declarators(body);
    let body = masked.as_slice();
    let mut bound = protected_formals.clone();
    let mut argument_depth = 0usize;
    let mut call_closes: BTreeSet<usize> = BTreeSet::new();
    for index in 0..body.len() {
        if call_closes.remove(&index) {
            argument_depth = argument_depth.saturating_sub(1);
        }
        let text = body[index];
        if !is_name(text) {
            continue;
        }
        if body.get(index + 1) == Some(&"(") {
            // FQ-24 hook (K5-BUILTIN-EXPECT-ROOT-CLOSURE, rule 5b): begin. A
            // literal-hint `__builtin_expect ( E , K )` is no callee: its
            // tokens read as a parenthesised `E`, so a name of `E` is bound
            // exactly where the bare `( E )` binds it.
            if crate::builtin_expect_root::literal_hint_tokens(body, index).is_some() {
                continue;
            }
            // FQ-24 hook (K5-BUILTIN-EXPECT-ROOT-CLOSURE, rule 5b): end
            if let Some(close) = matching_close(body, index + 1, "(", ")") {
                argument_depth += 1;
                call_closes.insert(close);
            } else {
                // An unbalanced call list: refuse every name after it.
                argument_depth += 1;
            }
            continue;
        }
        if argument_depth > 0 {
            bound.insert(text.to_owned());
            continue;
        }
        if is_written_at(body, index) {
            bound.insert(text.to_owned());
        }
    }
    // Card W47-LEXICAL-CLOSURE-NESTED-ASSIGNMENT (rule 10o): a parenthesised
    // destination or operand (`(x) = …`, `(x)++`, `&(x)`, the spelling of a
    // macro-expanded write) is a write the adjacency test above does not see.
    bound.extend(crate::lexical_nested_assignment::written_names(body));
    bound
}

/// Card **W43-INDIRECT-ACCESS-GENERAL**: what one level of indirection through
/// a declared name designates, when that is a scalar object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScalarElement {
    /// `SCALAR * name`: exactly one `*` over a specifier list the classifier
    /// resolves to [`DeclaredType::Scalar`], no array modifier.
    Pointer,
    /// `SCALAR name [ N ]`: exactly one array dimension over such a list and no
    /// `*`. A formal spelled this way is a pointer (C11 6.7.6.3p7); a local is
    /// an automatic array. Either way one subscript designates one scalar.
    Array,
}

/// Card **W43-INDEX-TRAVERSAL**: the single-level pointer objects whose
/// arithmetic, copies and null tests the traversal rules read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PointerKind {
    /// `SCALAR * name`.
    Scalar,
    /// `SCALAR name [ N ]`: an array local or an array-spelled formal. It is
    /// never stepped in place (an array local is not an lvalue that `++`
    /// accepts, and the rule does not distinguish the formal).
    Array,
    /// `struct T * name`.
    Record,
}

/// Card **W44-CHAIN-SUBSCRIPT**: a single-dimension, unqualified array of a
/// named `struct` declared as a local or formal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RecordArrayKind {
    /// Automatic local `struct T a[N]`: same-object sub-object array.
    Local(String),
    /// Formal parameter `struct T a[N]` / `struct T a[]`: decays to
    /// `struct T *a` (C11 6.7.6.3p7), so indexing dereferences `a`.
    Formal(String),
}

/// The [`RecordArrayKind`] one declarator gives its name, if any.
fn record_array_element_of(
    model: &TypedAccessModel,
    specifiers: &[&str],
    declarator: &Declarator,
    formal: bool,
) -> Option<RecordArrayKind> {
    if declarator.stars != 0 || declarator.dimensions != 1 {
        return None;
    }
    let DeclaredType::Record(tag) = model.classify_specifiers(specifiers, 0) else {
        return None;
    };
    Some(if formal {
        RecordArrayKind::Formal(tag)
    } else {
        RecordArrayKind::Local(tag)
    })
}

/// Record one declaration's record-array answer, retiring the name on a
/// conflicting redeclaration in an inner scope.
fn record_record_array(
    record_arrays: &mut BTreeMap<String, Option<RecordArrayKind>>,
    name: &str,
    kind: Option<RecordArrayKind>,
) {
    match record_arrays.get(name) {
        Some(existing) if *existing != kind => {
            record_arrays.insert(name.to_owned(), None);
        }
        Some(_) => {}
        None => {
            record_arrays.insert(name.to_owned(), kind);
        }
    }
}

/// The [`ScalarElement`] one declarator gives its name, if any. `volatile` and
/// `_Atomic` specifier lists are never `Scalar`, so neither is ever an element.
fn scalar_element(
    model: &TypedAccessModel,
    specifiers: &[&str],
    declarator: &Declarator,
) -> Option<ScalarElement> {
    if model.classify_specifiers(specifiers, 0) != DeclaredType::Scalar {
        return None;
    }
    match (declarator.stars, declarator.dimensions) {
        (1, 0) => Some(ScalarElement::Pointer),
        (0, 1) => Some(ScalarElement::Array),
        _ => None,
    }
}

/// Record one declaration's element answer. A second declaration of the same
/// name with a different answer (a shadowing redeclaration) makes the name
/// unusable, exactly as [`record_variable`] does for the declared type.
fn record_element(
    elements: &mut BTreeMap<String, Option<ScalarElement>>,
    name: &str,
    element: Option<ScalarElement>,
) {
    match elements.get(name) {
        Some(existing) if *existing != element => {
            elements.insert(name.to_owned(), None);
        }
        Some(_) => {}
        None => {
            elements.insert(name.to_owned(), element);
        }
    }
}

#[cfg_attr(not(feature = "indirect-census"), allow(unused_variables))]
fn record_variable(
    variables: &mut BTreeMap<String, DeclaredType>,
    name: String,
    kind: DeclaredType,
    census: &mut DeclCensus,
) {
    match variables.get(&name) {
        // A redeclaration in an inner scope with a different declared type
        // makes the name unusable rather than silently keeping either type.
        Some(existing) if *existing != kind => {
            note_name_opaque!(
                census,
                name,
                Some(crate::indirect_census::OpaqueCause::ShadowedByDifferentType)
            );
            variables.insert(name, DeclaredType::Opaque);
        }
        Some(_) => {}
        None => {
            variables.insert(name, kind);
        }
    }
}

#[cfg_attr(not(feature = "indirect-census"), allow(unused_variables))]
fn read_parameters(
    model: &TypedAccessModel,
    parameters: &[&str],
    variables: &mut BTreeMap<String, DeclaredType>,
    elements: &mut BTreeMap<String, Option<ScalarElement>>,
    record_arrays: &mut BTreeMap<String, Option<RecordArrayKind>>,
    pointed: &mut PointedNames,
    census: &mut DeclCensus,
) -> bool {
    // Card CG26-VARIADICS (rule 11w): a variadic definition's trailing
    // `, ...` declares no object, so the named parameters before it are the
    // whole declared set. The tokenizer delivers the ellipsis as three `.`
    // tokens; a `.` inside a function-pointer formal's own parameter list
    // (`int (*log)(const char *, ...)`) is checked by
    // `function_pointer_declarator`, while any `.` in a non-fp group still
    // refuses below (card CG11-FUNCTION-POINTER-PARAMETER-CLOSURE).
    let parameters = crate::variadic_tail::named_parameters(parameters);
    if let Some(offending) = parameters
        .iter()
        .find(|text| matches!(**text, "{" | "}" | ";" | "="))
    {
        note_refusal!(
            census,
            crate::indirect_census::DeclRefusal::ParameterListToken((*offending).to_owned())
        );
        return false;
    }
    if parameters.is_empty() || parameters == ["void"] {
        return true;
    }
    for group in parameter_groups(parameters) {
        model
            .record_types
            .declared(group, Position::Parameter, pointed);
        // Card FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS /
        // CG11-FUNCTION-POINTER-PARAMETER-CLOSURE: a function-pointer formal
        // `R ( * cb ) ( P )` declares `cb` with no committed type (`Opaque`,
        // which no typed rule admits) instead of refusing every declaration
        // of the function. Any other parenthesised parameter still refuses
        // them all, as before.
        if group.iter().any(|text| matches!(*text, "(" | ")")) {
            let Some(name) = function_pointer_declarator(group) else {
                let offending = group
                    .iter()
                    .find(|text| matches!(**text, "(" | ")"))
                    .copied()
                    .unwrap_or("(");
                note_refusal!(
                    census,
                    crate::indirect_census::DeclRefusal::ParameterListToken(offending.to_owned())
                );
                return false;
            };
            note_name_opaque!(
                census,
                name,
                Some(crate::indirect_census::OpaqueCause::FunctionPointerDeclarator)
            );
            record_element(elements, name, None);
            record_record_array(record_arrays, name, None);
            record_variable(variables, name.to_owned(), DeclaredType::Opaque, census);
            continue;
        }
        if group.contains(&".") {
            note_refusal!(
                census,
                crate::indirect_census::DeclRefusal::ParameterListToken(".".to_owned())
            );
            return false;
        }
        let Some((specifiers, declarator)) = split_declarator(group) else {
            note_refusal!(
                census,
                crate::indirect_census::DeclRefusal::ParameterDeclarator
            );
            return false;
        };
        // FQ-22 / K4-TYPEDEF-POINTER-LOCAL-ELEMENT (rule 68a): a formal spelled
        // through an agreeing pointer typedef to a scalar or struct reads as
        // its pointer spelling.
        let element = scalar_element(model, &specifiers, &declarator)
            .or_else(|| model.pointer_typedef_formal_element(&specifiers, &declarator));
        let rec_array = record_array_element_of(model, &specifiers, &declarator, true);
        let Some(name) = declarator.name else {
            continue;
        };
        let mut note = OpaqueNote::default();
        let kind = match model.declared_type_noting(
            &specifiers,
            declarator.stars,
            declarator.array,
            &mut note,
        ) {
            DeclaredType::Opaque => {
                if let Some(record_ptr) = model.pointer_typedef_record_pointer(
                    &specifiers,
                    declarator.stars,
                    declarator.dimensions,
                    declarator.array,
                ) {
                    note = OpaqueNote::default();
                    record_ptr
                } else {
                    DeclaredType::Opaque
                }
            }
            other => other,
        };
        note_name_opaque!(census, name, note);
        record_element(elements, &name, element);
        record_record_array(record_arrays, &name, rec_array);
        record_variable(variables, name, kind, census);
    }
    true
}

#[cfg_attr(not(feature = "indirect-census"), allow(unused_variables))]
fn read_locals(
    model: &TypedAccessModel,
    body: &[&str],
    variables: &mut BTreeMap<String, DeclaredType>,
    elements: &mut BTreeMap<String, Option<ScalarElement>>,
    record_arrays: &mut BTreeMap<String, Option<RecordArrayKind>>,
    pointed: &mut PointedNames,
    census: &mut DeclCensus,
) -> bool {
    // Card W45-FB-BACKLOG-CUSTODY: the declaration inside an element
    // statement expression (`container_of`) is skipped, not read.
    let skipped = crate::legacy_c::list_iteration::element_expression_spans(body);
    for start in 0..body.len() {
        if start > 0 && !matches!(body[start - 1], "{" | "}" | ";" | "(" | ":") {
            continue;
        }
        if skipped
            .iter()
            .any(|(open, close)| *open < start && start <= *close)
        {
            continue;
        }
        if !is_declaration_candidate(body, start) {
            continue;
        }
        let Some(end) = statement_end(body, start) else {
            note_refusal!(
                census,
                crate::indirect_census::DeclRefusal::LocalStatementEnd
            );
            return false;
        };
        if !read_declaration(
            model,
            &body[start..end],
            variables,
            elements,
            record_arrays,
            census,
        ) {
            return false;
        }
        model
            .record_types
            .declared(&body[start..end], Position::Local, pointed);
    }
    true
}

/// Plain-name provenance cannot distinguish shadowed bindings. Reuse the
/// existing total-or-reject declaration reader, counting declaration runs
/// separately so same-type shadowing is excluded too. This admits no access.
pub(crate) fn unique_local_names(model: &TypedAccessModel, body: &[&str]) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut repeated = BTreeSet::new();
    // Card W45-FB-BACKLOG-CUSTODY: as in `read_locals`.
    let skipped = crate::legacy_c::list_iteration::element_expression_spans(body);
    for start in 0..body.len() {
        if start > 0 && !matches!(body[start - 1], "{" | "}" | ";" | "(" | ":") {
            continue;
        }
        if skipped
            .iter()
            .any(|(open, close)| *open < start && start <= *close)
        {
            continue;
        }
        if !is_declaration_candidate(body, start) {
            continue;
        }
        let Some(end) = statement_end(body, start) else {
            return BTreeSet::new();
        };
        let mut names = BTreeMap::new();
        if !read_declaration(
            model,
            &body[start..end],
            &mut names,
            &mut BTreeMap::new(),
            &mut BTreeMap::new(),
            &mut DeclCensus::default(),
        ) {
            return BTreeSet::new();
        }
        for name in names.into_keys() {
            if !seen.insert(name.clone()) {
                repeated.insert(name);
            }
        }
    }
    seen.retain(|name| !repeated.contains(name));
    seen
}

fn record_step_var(map: &mut BTreeMap<String, StepVarClass>, name: String, class: StepVarClass) {
    match map.get(&name) {
        Some(existing) if *existing != class => {
            map.insert(name, StepVarClass::Unreadable);
        }
        Some(_) => {}
        None => {
            map.insert(name, class);
        }
    }
}

fn classify_step_var(
    model: &TypedAccessModel,
    specifiers: &[&str],
    declarator: &Declarator,
) -> StepVarClass {
    if specifiers
        .iter()
        .any(|text| REJECTING_QUALIFIERS.contains(text))
    {
        return StepVarClass::Unreadable;
    }
    let is_scalar_spec = model.step_scalar_type_name(specifiers);
    if declarator.array {
        if declarator.stars == 0 && declarator.dimensions == 1 && is_scalar_spec {
            return StepVarClass::ScalarArray;
        }
        return StepVarClass::Unreadable;
    }
    match declarator.stars {
        0 => {
            if is_scalar_spec {
                return StepVarClass::Scalar;
            }
            if model.pointer_typedef_formal_element(specifiers, declarator)
                == Some(ScalarElement::Pointer)
            {
                return StepVarClass::ScalarPointer;
            }
            if model
                .pointer_typedef_record_pointer(specifiers, 0, 0, false)
                .is_some()
            {
                return StepVarClass::RecordPointer;
            }
            StepVarClass::Unreadable
        }
        1 => {
            if is_scalar_spec {
                return StepVarClass::ScalarPointer;
            }
            if matches!(
                model.classify_specifiers(specifiers, 0),
                DeclaredType::Record(_)
            ) {
                return StepVarClass::RecordPointer;
            }
            StepVarClass::Unreadable
        }
        _ => StepVarClass::Unreadable,
    }
}

fn poison_unreadable_group(map: &mut BTreeMap<String, StepVarClass>, group: &[&str]) {
    if let Some(name) = function_pointer_declarator(group) {
        record_step_var(map, name.to_owned(), StepVarClass::Unreadable);
        return;
    }
    let mut brace_depth = 0usize;
    let mut prev: Option<&str> = None;
    for &tok in group {
        match tok {
            "{" => brace_depth += 1,
            "}" => brace_depth = brace_depth.saturating_sub(1),
            _ if brace_depth == 0
                && is_name(tok)
                && !matches!(prev, Some("struct" | "union" | "enum")) =>
            {
                record_step_var(map, tok.to_owned(), StepVarClass::Unreadable);
            }
            _ => {}
        }
        prev = Some(tok);
    }
}

/// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: collect per-variable
/// [`StepVarClass`] facts across parameters and locals without aborting on
/// unrelated unreadable sibling declarations. Any unreadable declaration group
/// poisons its own declared names to [`StepVarClass::Unreadable`]; any
/// conflicting redeclaration of a name also poisons it to `Unreadable`.
fn read_step_vars(
    model: &TypedAccessModel,
    parameters: &[&str],
    body: &[&str],
) -> BTreeMap<String, StepVarClass> {
    let mut map = BTreeMap::new();

    // Parameters.
    let named_params = crate::variadic_tail::named_parameters(parameters);
    if !named_params.is_empty() && named_params != ["void"] {
        for group in parameter_groups(named_params) {
            if group
                .iter()
                .any(|text| matches!(*text, "{" | "}" | "." | ";" | "=" | "(" | ")"))
            {
                poison_unreadable_group(&mut map, group);
                continue;
            }
            if let Some((specifiers, declarator)) = split_declarator(group) {
                if let Some(name) = declarator.name.clone() {
                    let class = classify_step_var(model, &specifiers, &declarator);
                    record_step_var(&mut map, name, class);
                }
            } else {
                poison_unreadable_group(&mut map, group);
            }
        }
    }

    // Locals.
    let skipped = crate::legacy_c::list_iteration::element_expression_spans(body);
    for start in 0..body.len() {
        if start > 0 && !matches!(body[start - 1], "{" | "}" | ";" | "(" | ":") {
            continue;
        }
        if skipped
            .iter()
            .any(|(open, close)| *open < start && start <= *close)
        {
            continue;
        }
        if !is_declaration_candidate(body, start) {
            continue;
        }
        let Some(end) = statement_end(body, start) else {
            // Malformed or over-limit declaration: fail-closed for the whole map.
            return BTreeMap::new();
        };
        let declaration = &body[start..end];
        let mut groups = split_top_level(declaration, ",").into_iter();
        let Some(first_raw) = groups.next() else {
            continue;
        };
        let first = truncate_at_initializer(&first_raw);
        if unreadable_declarator_token(&first).is_some() {
            poison_unreadable_group(&mut map, &first);
            for group in groups {
                let group = truncate_at_initializer(&group);
                poison_unreadable_group(&mut map, &group);
            }
            continue;
        }
        let Some((specifiers, first_decl)) = split_declarator(&first) else {
            poison_unreadable_group(&mut map, &first);
            for group in groups {
                let group = truncate_at_initializer(&group);
                poison_unreadable_group(&mut map, &group);
            }
            continue;
        };
        if let Some(name) = first_decl.name.clone() {
            let class = classify_step_var(model, &specifiers, &first_decl);
            record_step_var(&mut map, name, class);
        }
        for group in groups {
            let group = truncate_at_initializer(&group);
            if unreadable_declarator_token(&group).is_some() {
                poison_unreadable_group(&mut map, &group);
                continue;
            }
            if let Some(decl) = read_declarator(&group) {
                if let Some(name) = decl.name.clone() {
                    let class = classify_step_var(model, &specifiers, &decl);
                    record_step_var(&mut map, name, class);
                }
            } else {
                poison_unreadable_group(&mut map, &group);
            }
        }
    }

    map
}

#[cfg_attr(not(feature = "indirect-census"), allow(unused_variables))]
fn read_declaration(
    model: &TypedAccessModel,
    declaration: &[&str],
    variables: &mut BTreeMap<String, DeclaredType>,
    elements: &mut BTreeMap<String, Option<ScalarElement>>,
    record_arrays: &mut BTreeMap<String, Option<RecordArrayKind>>,
    census: &mut DeclCensus,
) -> bool {
    // Initializers are dropped before the declarator is read: an initializer
    // may contain calls, aggregates and commas that say nothing about the
    // declared type. What remains must be a declarator this reader understands.
    let mut groups = split_top_level(declaration, ",").into_iter();
    let Some(first) = groups.next() else {
        note_refusal!(
            census,
            crate::indirect_census::DeclRefusal::LocalEmptyDeclaration
        );
        return false;
    };
    let first = truncate_at_initializer(&first);
    if let Some(offending) = unreadable_declarator_token(&first) {
        note_refusal!(
            census,
            crate::indirect_census::DeclRefusal::LocalDeclaratorToken(offending.to_owned())
        );
        return false;
    }
    let Some((specifiers, declarator)) = split_declarator(&first) else {
        note_refusal!(
            census,
            crate::indirect_census::DeclRefusal::LocalSplitDeclarator
        );
        return false;
    };
    let mut declarators = vec![declarator];
    for group in groups {
        let group = truncate_at_initializer(&group);
        if let Some(offending) = unreadable_declarator_token(&group) {
            note_refusal!(
                census,
                crate::indirect_census::DeclRefusal::LocalDeclaratorToken(offending.to_owned())
            );
            return false;
        }
        let Some(declarator) = read_declarator(&group) else {
            note_refusal!(
                census,
                crate::indirect_census::DeclRefusal::LocalReadDeclarator
            );
            return false;
        };
        declarators.push(declarator);
    }
    for declarator in declarators {
        // K4-TYPEDEF-POINTER-LOCAL-ELEMENT (rule 68a): a block-scope local
        // spelled through an agreeing pointer typedef to a scalar or struct
        // reads as its pointer spelling.
        let element = scalar_element(model, &specifiers, &declarator)
            .or_else(|| model.pointer_typedef_formal_element(&specifiers, &declarator));
        let rec_array = record_array_element_of(model, &specifiers, &declarator, false);
        let Some(name) = declarator.name else {
            continue;
        };
        let mut note = OpaqueNote::default();
        let kind = match model.declared_type_noting(
            &specifiers,
            declarator.stars,
            declarator.array,
            &mut note,
        ) {
            DeclaredType::Opaque => {
                if let Some(record_ptr) = model.pointer_typedef_record_pointer(
                    &specifiers,
                    declarator.stars,
                    declarator.dimensions,
                    declarator.array,
                ) {
                    note = OpaqueNote::default();
                    record_ptr
                } else {
                    DeclaredType::Opaque
                }
            }
            other => other,
        };
        note_name_opaque!(census, name, note);
        record_element(elements, &name, element);
        record_record_array(record_arrays, &name, rec_array);
        record_variable(variables, name, kind, census);
    }
    true
}

/// Every name this unit declares at brace depth 0, read by the **same**
/// declaration reader `read_locals` uses. Card **BASE-TYPE-READER-CENSUS**.
///
/// A function *definition*'s declarator carries `(`, so `readable_declarator`
/// refuses it and no function name enters this set — which is what makes it a
/// file-scope **object** table. A declaration the reader will not read is
/// simply absent, so the census under-reports rather than over-reports.
#[cfg(feature = "indirect-census")]
fn file_scope_names(model: &TypedAccessModel, texts: &[&str]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut depth = 0usize;
    for start in 0..texts.len() {
        match texts[start] {
            "{" => {
                depth += 1;
                continue;
            }
            "}" => {
                depth = depth.saturating_sub(1);
                continue;
            }
            _ => {}
        }
        if depth != 0 {
            continue;
        }
        if start > 0 && !matches!(texts[start - 1], "{" | "}" | ";") {
            continue;
        }
        if !is_declaration_candidate(texts, start) {
            continue;
        }
        let Some(end) = statement_end(texts, start) else {
            continue;
        };
        let mut found = BTreeMap::new();
        if read_declaration(
            model,
            &texts[start..end],
            &mut found,
            &mut BTreeMap::new(),
            &mut BTreeMap::new(),
            &mut DeclCensus::default(),
        ) {
            names.extend(found.into_keys());
        }
    }
    names
}

/// The first token that makes a declarator unreadable, if any: a nested
/// declarator, a function parameter list, a bitfield width or an aggregate.
/// A declarator this answers `Some` for refuses its whole function.
///
/// Card **BASE-TYPE-READER-CENSUS** replaced the predicate `readable_declarator`
/// — which was `self.is_none()` — with this, because the census reports *which*
/// token refused and a second reader answering that question could disagree
/// with the first. The refusal set is unchanged.
fn unreadable_declarator_token<'a>(group: &[&'a str]) -> Option<&'a str> {
    group
        .iter()
        .copied()
        .find(|text| matches!(*text, "{" | "}" | "(" | ")" | ":"))
}

fn truncate_at_initializer<'a>(group: &[&'a str]) -> Vec<&'a str> {
    let mut depth = 0usize;
    for (index, text) in group.iter().enumerate() {
        match *text {
            "[" | "(" | "{" => depth += 1,
            "]" | ")" | "}" => depth = depth.saturating_sub(1),
            "=" if depth == 0 => return group[..index].to_vec(),
            _ => {}
        }
    }
    group.to_vec()
}

fn split_top_level<'a>(texts: &[&'a str], separator: &str) -> Vec<Vec<&'a str>> {
    let mut groups = vec![Vec::new()];
    let mut depth = 0usize;
    for text in texts {
        match *text {
            "[" | "(" | "{" => depth += 1,
            "]" | ")" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
        if *text == separator && depth == 0 {
            groups.push(Vec::new());
            continue;
        }
        if let Some(last) = groups.last_mut() {
            last.push(*text);
        }
    }
    groups
}

/// Pointer bases dereferenced by the older direct scalar-field route.  The
/// existing total statement reader decides admission first; this walk only
/// recovers the exact `BASE -> FIELD` bases it accepted so flow can check their
/// alias and liveness obligations.  A direct record value's `BASE.FIELD` has
/// no pointer dereference and contributes no base.
pub(crate) fn scalar_field_noop_pointer_bases(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<Vec<String>> {
    (scalar_statement_accesses(texts, model, types)? > 0).then(|| {
        let mut bases = Vec::new();
        for window in texts.windows(4) {
            let [base, "-", ">", _field] = window else {
                continue;
            };
            if matches!(types.declared(base), Some(DeclaredType::RecordPointer(_)))
                && !bases.iter().any(|seen| seen == base)
            {
                bases.push((*base).to_owned());
            }
        }
        bases
    })
}

/// The base of one exactly-shaped scalar member store through a record pointer
/// this function may bind to a tracked identity.
///
/// This is deliberately disjoint from [`scalar_field_noop_pointer_bases`]'s premise 8.
/// That rule may erase an access only when the base can never carry custody;
/// this rule admits a bound base only as an explicit instruction whose
/// flow-sensitive transfer rechecks the base's live identity.  The syntax is
/// exactly `BASE -> FIELD = RHS`: one selection, one simple assignment, a
/// scalar field, and a scalar-only right-hand side with no access of its own.
/// Calls, member chains, subscripts, dereferences, pointer fields and a second
/// assignment all remain refused.
/// Whether the pair at `at..at + 2` is a `++`/`--` step. When `tokens` is
/// supplied, respects `Token.separated_sign` via [`crate::legacy_c::Token::is_step_pair`];
/// otherwise falls back to the fail-closed text window.
fn is_step_at(texts: &[&str], tokens: Option<&[crate::legacy_c::Token]>, at: usize) -> bool {
    if let Some(tokens) = tokens {
        tokens
            .get(at..at + 2)
            .is_some_and(crate::legacy_c::Token::is_step_pair)
    } else {
        matches!(texts.get(at..at + 2), Some(["+", "+"] | ["-", "-"]))
    }
}

/// Whether the slice contains any `++`/`--` step.
fn contains_step(texts: &[&str], tokens: Option<&[crate::legacy_c::Token]>) -> bool {
    if let Some(tokens) = tokens {
        crate::legacy_c::Token::contains_step(tokens)
    } else {
        texts
            .windows(2)
            .any(|pair| matches!(pair, ["+", "+"] | ["-", "-"]))
    }
}

#[cfg(test)]
pub(crate) fn scalar_member_store_base<'a>(
    texts: &'a [&'a str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<&'a str> {
    scalar_member_store_base_inner(texts, None, model, types)
}

/// Card **TOKENIZER-STEP-ADJACENCY-OTHER-READERS**: [`scalar_member_store_base`]
/// over the tokens themselves, so `s->a = x - -1` is not misread as a step.
pub(crate) fn scalar_member_store_base_tokens<'a>(
    tokens: &'a [crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<&'a str> {
    let texts = tokens
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    scalar_member_store_base_inner(&texts, Some(tokens), model, types)
}

fn scalar_member_store_base_inner<'a>(
    texts: &[&'a str],
    tokens: Option<&[crate::legacy_c::Token]>,
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<&'a str> {
    let [base, "-", ">", field, "=", right @ ..] = texts else {
        return None;
    };
    if !is_name(base) || !is_name(field) || !types.may_bind(base) || types.function_pointer_formals
    {
        return None;
    }
    let Some(DeclaredType::RecordPointer(tag)) = types.declared_type(base) else {
        return None;
    };
    // Card FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS: this route lowers to an
    // instruction whose flow check refuses a base that is not one settled
    // identity, and it runs before the statement's refusal reaches the later
    // fallbacks (the Clang-typed statement reading, rule 10k). A record the
    // reader now reads past a function-pointer member stays outside it, so
    // every statement keeps the route order it had: the reader repair only
    // admits, it never hands a decided statement to a refusing route.
    let right_tokens = tokens.map(|tokens| &tokens[5..]);
    if !model.scalar_field_of_a_fully_read_record(tag, field)
        || right.is_empty()
        || right.contains(&"=")
        || contains_step(right, right_tokens)
        || scalar_statement_accesses(right, model, types) != Some(0)
    {
        return None;
    }
    Some(base)
}

/// Card **W43-INDIRECT-ACCESS-GENERAL**: what one admitted typed scalar
/// access statement asks of the flow analysis.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TypedScalarPlan {
    /// Every name the statement dereferences — `*B`, `B[I]` or `B->F` — in
    /// first-occurrence order, without repeats. Each must pass the dereference
    /// obligation at the statement.
    pub(crate) bases: Vec<String>,
    /// The subset of `bases` read through `->`, whose C02-P-ALIAS may-alias
    /// obligation travels with the instruction exactly as a modeled read's does.
    pub(crate) record_bases: Vec<String>,
    /// The declared scalar variable the statement writes, when its destination
    /// is a plain name rather than an access.
    pub(crate) destination: Option<String>,
    /// Whether the statement writes through `*B` or `B[I]`. Such a write may
    /// reach any byte of the object `B` points into — a character-typed one
    /// can rewrite a pointer object's representation without undefined
    /// behaviour — so the flow analysis bounds its effect on bindings exactly
    /// as the refusal it replaces did. A member store `B->F` or `S.F` writes
    /// one scalar member and nothing else.
    pub(crate) writes_through_pointer: bool,
}

impl TypedScalarPlan {
    fn add_base(&mut self, base: &str, record: bool) {
        if !self.bases.iter().any(|known| known == base) {
            self.bases.push(base.to_owned());
        }
        if record && !self.record_bases.iter().any(|known| known == base) {
            self.record_bases.push(base.to_owned());
        }
    }

    fn merge_bases(&mut self, other: &Self) {
        for base in &other.bases {
            let record = other.record_bases.iter().any(|known| known == base);
            self.add_base(base, record);
        }
    }
}

/// One access in operand position: the index just past it, the name it
/// dereferences (none for `S . F`) and whether that name is a record pointer.
struct TypedAccess<'a> {
    end: usize,
    base: Option<&'a str>,
    record: bool,
}

impl TypedAccess<'_> {
    /// `*B` or `B[I]`: an access through a scalar pointer or array, as opposed
    /// to a member selection.
    fn through_pointer(&self) -> bool {
        self.base.is_some() && !self.record
    }
}

/// Whether the token at `at` continues an access into something this rule
/// does not admit: another member, a subscript or a call.
fn continues_access(texts: &[&str], at: usize) -> bool {
    match texts.get(at).copied() {
        Some(".") | Some("[") | Some("(") => true,
        Some("-") => texts.get(at + 1) == Some(&">"),
        _ => false,
    }
}

/// Maximum nesting depth of computed pointer offsets `P ± E` unwound in a
/// single `*(...)` access (matching `pointer_offset_place::MAX_OFFSET_DEPTH`).
const MAX_COMPUTED_POINTER_DEPTH: usize = 8;

/// Card **W43-INDEX-TRAVERSAL-COMPUTED-POINTER-ACCESS**: unwind a parenthesised
/// computed pointer expression (`P + E`, `P - E`, `E + P`, and bounded nested
/// forms such as `P + i + 1` or `(P + i) - 1`) inside `*(...)`.
///
/// Returns the declared scalar-element pointer/array base name `P` and merges
/// any scalar read obligations discovered inside the offset expression(s) `E`
/// into `plan`. Strictly refuses pointer-to-pointer, `volatile`/`_Atomic`,
/// `union`, `struct`, `void *`, `E - P`, `P - Q`, `P + Q`, calls, steps,
/// assignments, and nesting deeper than [`MAX_COMPUTED_POINTER_DEPTH`].
fn computed_pointer_base<'a>(
    mut texts: &[&'a str],
    mut tokens: Option<&[crate::legacy_c::Token]>,
    model: &TypedAccessModel,
    types: &FunctionTypes,
    plan: &mut TypedScalarPlan,
    extension: &AccessExtension<'_>,
    depth: usize,
) -> Option<&'a str> {
    while texts.len() >= 2
        && texts[0] == "("
        && matching_close(texts, 0, "(", ")") == Some(texts.len() - 1)
    {
        texts = &texts[1..texts.len() - 1];
        tokens = tokens.map(|tokens| &tokens[1..tokens.len() - 1]);
    }
    if let [name] = texts {
        return (is_name(name) && types.scalar_element(name).is_some()).then_some(*name);
    }
    if depth >= MAX_COMPUTED_POINTER_DEPTH || texts.len() < 3 {
        return None;
    }
    // Collect top-level (depth 0) binary `+` / `-` positions, skipping `->`
    // and `++`/`--` step pairs.
    let mut split_positions = Vec::new();
    let mut paren_depth = 0usize;
    for (pos, &text) in texts.iter().enumerate() {
        match text {
            "(" | "[" => paren_depth += 1,
            ")" | "]" => paren_depth = paren_depth.checked_sub(1)?,
            "+" | "-" if paren_depth == 0 && pos > 0 && pos + 1 < texts.len() => {
                if text == "-" && texts.get(pos + 1) == Some(&">") {
                    continue;
                }
                if is_step_at(texts, tokens, pos) || is_step_at(texts, tokens, pos - 1) {
                    continue;
                }
                split_positions.push(pos);
            }
            _ => {}
        }
    }
    if paren_depth != 0 {
        return None;
    }
    // Scan right-to-left to match C's left-associativity for `+` and `-`.
    for pos in split_positions.into_iter().rev() {
        let op = texts[pos];
        let left = &texts[..pos];
        let left_tokens = tokens.map(|tokens| &tokens[..pos]);
        let right = &texts[pos + 1..];
        let right_tokens = tokens.map(|tokens| &tokens[pos + 1..]);

        // Case 1: `P + E` or `P - E`.
        let mut left_plan = TypedScalarPlan::default();
        let mut right_plan = TypedScalarPlan::default();
        if let Some(base) = computed_pointer_base(
            left,
            left_tokens,
            model,
            types,
            &mut left_plan,
            extension,
            depth + 1,
        ) && typed_operand_expression(
            right,
            right_tokens,
            model,
            types,
            &mut right_plan,
            false,
            extension,
        )
        .is_some()
        {
            plan.merge_bases(&left_plan);
            plan.merge_bases(&right_plan);
            return Some(base);
        }

        // Case 2: `E + P` (commutative `+` only; `E - P` is never valid C).
        if op == "+" {
            let mut left_plan = TypedScalarPlan::default();
            let mut right_plan = TypedScalarPlan::default();
            if typed_operand_expression(
                left,
                left_tokens,
                model,
                types,
                &mut left_plan,
                false,
                extension,
            )
            .is_some()
                && let Some(base) = computed_pointer_base(
                    right,
                    right_tokens,
                    model,
                    types,
                    &mut right_plan,
                    extension,
                    depth + 1,
                )
            {
                plan.merge_bases(&left_plan);
                plan.merge_bases(&right_plan);
                return Some(base);
            }
        }
    }
    None
}

/// Parse one typed scalar access at `index` (card
/// **W43-INDIRECT-ACCESS-GENERAL**, extended by
/// **W43-INDEX-TRAVERSAL-COMPUTED-POINTER-ACCESS** for `*(P ± E)`). Every
/// premise is a declaration fact this function's reader committed to; nothing
/// is inferred from spelling alone.
fn typed_access<'a>(
    texts: &[&'a str],
    tokens: Option<&[crate::legacy_c::Token]>,
    index: usize,
    model: &TypedAccessModel,
    types: &FunctionTypes,
    plan: &mut TypedScalarPlan,
    extension: &AccessExtension<'_>,
) -> Option<TypedAccess<'a>> {
    let text = *texts.get(index)?;
    if text == "*" {
        let next = *texts.get(index + 1)?;
        if next == "(" {
            let close = matching_close(texts, index + 1, "(", ")")?;
            let end = close + 1;
            if continues_access(texts, end) || is_step_at(texts, tokens, end) {
                return None;
            }
            let inner = &texts[index + 2..close];
            let inner_tokens = tokens.map(|tokens| &tokens[index + 2..close]);
            let mut offset_plan = TypedScalarPlan::default();
            let base = computed_pointer_base(
                inner,
                inner_tokens,
                model,
                types,
                &mut offset_plan,
                extension,
                0,
            )?;
            plan.merge_bases(&offset_plan);
            return Some(TypedAccess {
                end,
                base: Some(base),
                record: false,
            });
        }
        if !is_name(next) || types.scalar_element(next) != Some(ScalarElement::Pointer) {
            return None;
        }
        let end = index + 2;
        // `* p ++` increments the pointer, not the object: never an access here.
        if continues_access(texts, end) || is_step_at(texts, tokens, end) {
            return None;
        }
        return Some(TypedAccess {
            end,
            base: Some(next),
            record: false,
        });
    }
    if !is_name(text) {
        return None;
    }
    match (texts.get(index + 1).copied(), texts.get(index + 2).copied()) {
        (Some("-"), Some(">")) => {
            let field = *texts.get(index + 3)?;
            let Some(DeclaredType::RecordPointer(tag)) = types.declared(text) else {
                return None;
            };
            if !is_name(field) || !model.scalar_field(tag, field) {
                return None;
            }
            let end = index + 4;
            (!continues_access(texts, end)).then_some(TypedAccess {
                end,
                base: Some(text),
                record: true,
            })
        }
        (Some("."), _) => {
            let field = *texts.get(index + 2)?;
            let Some(DeclaredType::Record(tag)) = types.declared(text) else {
                return None;
            };
            if !is_name(field) || !model.scalar_field(tag, field) {
                return None;
            }
            let end = index + 3;
            (!continues_access(texts, end)).then_some(TypedAccess {
                end,
                base: None,
                record: false,
            })
        }
        (Some("["), _) => {
            types.scalar_element(text)?;
            let close = matching_close(texts, index + 1, "[", "]")?;
            let subscript = &texts[index + 2..close];
            // Card W43-INDEX-TRAVERSAL, a fail-closed repair: the index must
            // not write. `scalar_statement_accesses` admits `+`, `-` and `=`
            // as punctuation, so `out[m++] = c` was admitted with `m`'s old
            // branch fact kept, and a later `if (m)` could prune the branch C
            // takes. An index that increments, decrements or assigns now
            // refuses here; `crate::index_traversal::stepped_access` admits
            // the `[ X ++ ]` shape with the forget it needs.
            let subscript_tokens = tokens.map(|tokens| &tokens[index + 2..close]);
            if subscript.is_empty()
                || scalar_statement_accesses(subscript, model, types) != Some(0)
                || subscript.contains(&"=")
                || contains_step(subscript, subscript_tokens)
            {
                return None;
            }
            let end = close + 1;
            (!continues_access(texts, end)).then_some(TypedAccess {
                end,
                base: Some(text),
                record: false,
            })
        }
        _ => None,
    }
}

/// Walk one scalar expression that may carry typed scalar accesses, adding
/// their bases to `plan`. Returns the number of accesses, or `None` on any
/// token outside the rule: a call, `&` in operand position, `,`, a lone `=`,
/// an increment, a pointer-valued name, or an unbalanced parenthesis.
fn typed_scalar_expression(
    texts: &[&str],
    tokens: Option<&[crate::legacy_c::Token]>,
    model: &TypedAccessModel,
    types: &FunctionTypes,
    plan: &mut TypedScalarPlan,
) -> Option<usize> {
    typed_operand_expression(texts, tokens, model, types, plan, false, &no_extension)
}

/// Card **W44-INDIRECT-CHAIN-ACCESS**: an opt-in reader for one access the
/// single-selection reader [`typed_access`] refuses, consulted by the walker
/// at every operand position and by the destination reader. Given the whole
/// run and a position it returns the index just past an access it admits, or
/// `None`. It records nothing here: the caller that supplied it rereads the
/// admitted run for the obligations its accesses carry
/// ([`crate::indirect_chain_access`]). Every pre-existing entry point passes
/// [`no_extension`], so each of their answers is unchanged.
pub(crate) type AccessExtension<'e> = dyn Fn(&[&str], usize) -> Option<usize> + 'e;

/// The extension every pre-existing entry point passes: it admits nothing.
fn no_extension(_: &[&str], _: usize) -> Option<usize> {
    None
}

/// The walker behind [`typed_scalar_expression`] and
/// [`typed_scalar_condition`]. `pointer_operands` additionally admits, as a
/// whole operand, a declared single-level pointer name ([`PointerKind`]) and
/// the null constant `( void * ) 0`: a **condition** compares or tests such a
/// value and discards it into a control-flow decision, which is exactly what
/// the lexical predicate already admits in `p < end` or `p != 0`. It reads the
/// pointer's value, never its object, so it carries no obligation. It is off
/// for every statement value, which must stay scalar.
fn typed_operand_expression(
    texts: &[&str],
    tokens: Option<&[crate::legacy_c::Token]>,
    model: &TypedAccessModel,
    types: &FunctionTypes,
    plan: &mut TypedScalarPlan,
    pointer_operands: bool,
    extension: &AccessExtension<'_>,
) -> Option<usize> {
    let mut accesses = 0usize;
    let mut expect_operand = true;
    let mut depth = 0usize;
    let mut index = 0usize;
    while index < texts.len() {
        let text = texts[index];
        if expect_operand {
            if pointer_operands && texts[index..].starts_with(&["(", "void", "*", ")"]) {
                // The null constant's cast; its operand `0` follows.
                index += 4;
                continue;
            }
            // Card W44-INDIRECT-CHAIN-ACCESS: an access the opt-in extension
            // admits (tried first, so `( * p ) . f -> g` is not read as a
            // parenthesised operand). With `no_extension` this never fires.
            if let Some(end) = extension(texts, index) {
                accesses += 1;
                index = end;
                expect_operand = false;
                continue;
            }
            if text == "(" {
                let close = matching_close(texts, index, "(", ")")?;
                let inner = &texts[index + 1..close];
                // A cast to a scalar type name: its operand follows.
                if !inner.is_empty() && model.scalar_type_name(inner) {
                    index = close + 1;
                    continue;
                }
                depth += 1;
                index += 1;
                continue;
            }
            if matches!(text, "-" | "+" | "!" | "~") {
                if is_step_at(texts, tokens, index) {
                    return None;
                }
                index += 1;
                continue;
            }
            if is_numeric_literal(text) || text == "__qcore_literal__" {
                expect_operand = false;
                index += 1;
                continue;
            }
            if let Some(access) = typed_access(texts, tokens, index, model, types, plan, extension)
            {
                accesses += 1;
                if let Some(base) = access.base {
                    plan.add_base(base, access.record);
                }
                index = access.end;
                expect_operand = false;
                continue;
            }
            if is_name(text)
                && texts.get(index + 1) != Some(&"(")
                && (model.enum_constants.contains(text)
                    || types.declared(text) == Some(&DeclaredType::Scalar)
                    || (pointer_operands && types.pointer_kind(text).is_some()))
            {
                expect_operand = false;
                index += 1;
                continue;
            }
            return None;
        }
        if text == ")" {
            depth = depth.checked_sub(1)?;
            index += 1;
            continue;
        }
        if is_step_at(texts, tokens, index) {
            return None;
        }
        match (text, texts.get(index + 1).copied().unwrap_or("")) {
            ("=", "=")
            | ("!", "=")
            | ("<", "=")
            | (">", "=")
            | ("<", "<")
            | (">", ">")
            | ("&", "&")
            | ("|", "|") => {
                index += 2;
                expect_operand = true;
                continue;
            }
            _ => {}
        }
        if matches!(
            text,
            "+" | "-" | "*" | "/" | "%" | "<" | ">" | "^" | "|" | "&" | "?" | ":"
        ) {
            index += 1;
            expect_operand = true;
            continue;
        }
        return None;
    }
    (!expect_operand && depth == 0).then_some(accesses)
}

/// Exactly one typed access spanning `texts`, after enclosing parentheses.
/// `dereferencing` additionally requires a base: an increment is admitted only
/// through a pointer, while an assignment may also store into `S . F`.
fn single_typed_access(
    texts: &[&str],
    tokens: Option<&[crate::legacy_c::Token]>,
    model: &TypedAccessModel,
    types: &FunctionTypes,
    plan: &mut TypedScalarPlan,
    dereferencing: bool,
    extension: &AccessExtension<'_>,
) -> Option<()> {
    let mut texts = texts;
    let mut tokens = tokens;
    while texts.len() >= 2
        && texts[0] == "("
        && matching_close(texts, 0, "(", ")") == Some(texts.len() - 1)
    {
        texts = &texts[1..texts.len() - 1];
        tokens = tokens.map(|tokens| &tokens[1..tokens.len() - 1]);
    }
    let Some(access) = typed_access(texts, tokens, 0, model, types, plan, extension) else {
        // Card W44-INDIRECT-CHAIN-ACCESS: a whole-run access the opt-in
        // extension admits. It selects a scalar member, so it writes one
        // scalar and never through `*B`/`B[I]`.
        if extension(texts, 0) != Some(texts.len()) {
            return None;
        }
        plan.writes_through_pointer = false;
        return Some(());
    };
    if access.end != texts.len() || (dereferencing && access.base.is_none()) {
        return None;
    }
    if let Some(base) = access.base {
        plan.add_base(base, access.record);
    }
    plan.writes_through_pointer = access.through_pointer();
    Some(())
}

/// Card **W43-INDIRECT-ACCESS-GENERAL**: a complete statement whose every
/// memory access is a typed scalar access and whose destination and value are
/// scalar. The statement can neither acquire, release, transfer nor rebind a
/// tracked resource identity; what remains is the dereference obligation of
/// each base, which the flow analysis checks.
///
/// Admitted forms, over the statement's complete token text:
///
/// * `ACCESS = E` and `ACCESS op= E` (every compound operator, `<<=` and `>>=`
///   included), where `ACCESS` is `*B`, `B[I]`, `B->F` or `S.F`;
/// * `++ACCESS`, `--ACCESS`, `ACCESS++` and `ACCESS--` through a pointer,
///   never `*B++`;
/// * `X = E`, `X op= E` and `SCALAR_TYPE X = E` with `X` a declared scalar and
///   `E` carrying at least one access (`S.F` included).
///
/// `E` is built from numeric and character literals, declared scalars,
/// enumeration constants, casts to scalar type names and typed accesses, with
/// no call, no unary `&`, no comma, no nested assignment and no increment. An
/// access is `*B` (`B` declared `SCALAR *`), `B[I]` (`B` declared `SCALAR *` or
/// `SCALAR [N]`, `I` a scalar-only index), `B->F` (`B` declared `struct T *`,
/// `F` a scalar member of a completely read `struct T`) or `S.F` (`S` declared
/// `struct T`).
pub(crate) fn typed_scalar_statement(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<TypedScalarPlan> {
    typed_scalar_statement_with(texts, model, types, &no_extension)
}

/// Card **TOKENIZER-STEP-ADJACENCY-OTHER-READERS**: [`typed_scalar_statement`]
/// over the tokens themselves, so `a[i - -1] = x - -1` is not misread as a
/// step.
pub(crate) fn typed_scalar_statement_tokens(
    tokens: &[crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<TypedScalarPlan> {
    let texts = tokens
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    typed_scalar_statement_inner(
        &texts,
        Some(tokens),
        model,
        types,
        &no_extension,
        &no_extension,
        false,
    )
}

/// Card **W44-INDIRECT-CHAIN-ACCESS**: [`typed_scalar_statement`] with an
/// opt-in reader for accesses the single-selection reader refuses, admitted
/// wherever a typed access is (destination, increment operand, value).
pub(crate) fn typed_scalar_statement_with(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    extension: &AccessExtension<'_>,
) -> Option<TypedScalarPlan> {
    typed_scalar_statement_inner(texts, None, model, types, extension, extension, false)
}

/// Card **W44-CHAIN-NON-SCALAR-MEMBER**: [`typed_scalar_statement_with`] with
/// distinct LHS (scalar-only) and RHS (read-only) chain extensions, allowing
/// null/pointer comparison operands on the RHS when writing to a scalar
/// destination.
pub(crate) fn typed_scalar_statement_with_rhs(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    lhs_extension: &AccessExtension<'_>,
    rhs_extension: &AccessExtension<'_>,
    rhs_pointer_operands: bool,
) -> Option<TypedScalarPlan> {
    typed_scalar_statement_inner(
        texts,
        None,
        model,
        types,
        lhs_extension,
        rhs_extension,
        rhs_pointer_operands,
    )
}

fn typed_scalar_statement_inner(
    texts: &[&str],
    tokens: Option<&[crate::legacy_c::Token]>,
    model: &TypedAccessModel,
    types: &FunctionTypes,
    lhs_extension: &AccessExtension<'_>,
    rhs_extension: &AccessExtension<'_>,
    rhs_pointer_operands: bool,
) -> Option<TypedScalarPlan> {
    types.variables.as_ref()?;
    if texts.is_empty()
        || texts
            .iter()
            .any(|text| matches!(*text, "{" | "}" | ";" | ","))
    {
        return None;
    }
    let mut plan = TypedScalarPlan::default();
    let Some((equal, operator)) = statement_assignment(texts) else {
        let (body, body_tokens) = match texts {
            ["+", "+", rest @ ..] | ["-", "-", rest @ ..] if is_step_at(texts, tokens, 0) => {
                (rest, tokens.map(|tokens| &tokens[2..]))
            }
            [rest @ .., "+", "+"] | [rest @ .., "-", "-"]
                if is_step_at(texts, tokens, texts.len() - 2) =>
            {
                // `* p ++` is `* (p ++)`: it increments the pointer.
                if rest.first() == Some(&"*") {
                    return None;
                }
                (rest, tokens.map(|tokens| &tokens[..tokens.len() - 2]))
            }
            _ => return None,
        };
        single_typed_access(
            body,
            body_tokens,
            model,
            types,
            &mut plan,
            true,
            lhs_extension,
        )?;
        return Some(plan);
    };
    let left = &texts[..equal - operator];
    let left_tokens = tokens.map(|tokens| &tokens[..equal - operator]);
    let right = &texts[equal + 1..];
    let right_tokens = tokens.map(|tokens| &tokens[equal + 1..]);
    let lhs_access = single_typed_access(
        left,
        left_tokens,
        model,
        types,
        &mut plan,
        false,
        lhs_extension,
    )
    .is_some();
    if !lhs_access {
        plan = TypedScalarPlan::default();
        let (&name, specifiers) = left.split_last()?;
        if !is_name(name) || types.declared(name) != Some(&DeclaredType::Scalar) {
            return None;
        }
        if !specifiers.is_empty() && (operator != 0 || !model.scalar_type_name(specifiers)) {
            return None;
        }
        plan.destination = Some(name.to_owned());
    }
    let accesses = typed_operand_expression(
        right,
        right_tokens,
        model,
        types,
        &mut plan,
        rhs_pointer_operands,
        rhs_extension,
    )?;
    (lhs_access || accesses > 0).then_some(plan)
}

/// Card **W43-INDEX-TRAVERSAL**: a complete controlling expression (of an
/// `if`, `while`, `for`, `do`-`while` or `switch`) whose every memory access is
/// a typed scalar access, and which therefore reads memory and decides a branch
/// without writing, calling or binding anything.
///
/// Built by the same walker as a statement's value ([`typed_scalar_expression`])
/// with one widening that only a condition may have: a declared single-level
/// pointer name and the null constant are admitted as whole operands, so
/// `p != 0 && *p != ':'` and `p < end && *p` read like the lexical
/// predicate's `p < end`. No call, brace, comma, unary `&`, assignment or
/// increment is admitted, and at least one access is required (a condition
/// with none is the lexical predicate's, not this rule's). Every base the plan
/// names keeps its dereference obligation, which the flow analysis checks at
/// the header **even for an operand a short-circuit could skip**: requiring an
/// obligation that was not needed can only refuse more.
pub(crate) fn typed_scalar_condition(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<TypedScalarPlan> {
    typed_scalar_condition_with(texts, model, types, &no_extension)
}

/// Card **W44-INDIRECT-CHAIN-ACCESS**: [`typed_scalar_condition`] with the
/// same opt-in reader as [`typed_scalar_statement_with`].
pub(crate) fn typed_scalar_condition_with(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    extension: &AccessExtension<'_>,
) -> Option<TypedScalarPlan> {
    types.variables.as_ref()?;
    if texts.is_empty()
        || texts
            .iter()
            .any(|text| matches!(*text, "{" | "}" | ";" | ","))
    {
        return None;
    }
    let mut plan = TypedScalarPlan::default();
    let accesses = typed_operand_expression(texts, None, model, types, &mut plan, true, extension)?;
    (accesses > 0).then_some(plan)
}

/// Card **W43-INDEX-TRAVERSAL**: whether `texts` is a scalar value with no
/// memory access at all — declared scalars, enumeration constants, numeric and
/// character literals, casts to scalar type names and arithmetic. The offset
/// of a pointer step must be one.
pub(crate) fn is_scalar_value_expression(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> bool {
    is_scalar_value_expression_inner(texts, None, model, types)
}

/// Card **TOKENIZER-STEP-ADJACENCY-OTHER-READERS**:
/// [`is_scalar_value_expression`] over the tokens themselves, so `a - -1` is
/// read as binary and unary minus rather than `--`.
pub(crate) fn is_scalar_value_expression_tokens(
    tokens: &[crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> bool {
    let texts = tokens
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    is_scalar_value_expression_inner(&texts, Some(tokens), model, types)
}

fn is_scalar_value_expression_inner(
    texts: &[&str],
    tokens: Option<&[crate::legacy_c::Token]>,
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> bool {
    types.variables.is_some()
        && !texts.is_empty()
        && !texts
            .iter()
            .any(|text| matches!(*text, "{" | "}" | ";" | ","))
        && typed_scalar_expression(texts, tokens, model, types, &mut TypedScalarPlan::default())
            == Some(0)
}

/// Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: whether `tokens` is a pure
/// scalar value expression with no memory access, call, assignment, or step,
/// evaluated using per-variable [`FunctionTypes::step_is_scalar`] and
/// [`TypedAccessModel::step_scalar_type_name`] so it works even when an
/// unrelated sibling declaration made [`FunctionTypes::is_readable`] false.
pub(crate) fn is_step_scalar_value_expression_tokens(
    tokens: &[crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> bool {
    if tokens.is_empty() {
        return false;
    }
    let texts: Vec<&str> = tokens.iter().map(|t| t.text.as_str()).collect();
    if texts
        .iter()
        .any(|text| matches!(*text, "{" | "}" | ";" | "," | "[" | "]" | "."))
    {
        return false;
    }
    let mut expect_operand = true;
    let mut depth = 0usize;
    let mut index = 0usize;
    while index < texts.len() {
        let text = texts[index];
        if expect_operand {
            if text == "(" {
                let Some(close) = matching_close(&texts, index, "(", ")") else {
                    return false;
                };
                let inner = &texts[index + 1..close];
                if !inner.is_empty() && model.step_scalar_type_name(inner) {
                    index = close + 1;
                    continue;
                }
                depth += 1;
                index += 1;
                continue;
            }
            if matches!(text, "-" | "+" | "!" | "~") {
                if is_step_at(&texts, Some(tokens), index) {
                    return false;
                }
                index += 1;
                continue;
            }
            if is_numeric_literal(text) || text == "__qcore_literal__" {
                expect_operand = false;
                index += 1;
                continue;
            }
            if is_name(text)
                && texts.get(index + 1) != Some(&"(")
                && (types.step_is_scalar(text) || model.is_enum_constant(text))
            {
                expect_operand = false;
                index += 1;
                continue;
            }
            return false;
        } else {
            if text == ")" {
                let Some(next_depth) = depth.checked_sub(1) else {
                    return false;
                };
                depth = next_depth;
                index += 1;
                continue;
            }
            // Two-token binary operators (`<<`, `>>`, `<=`, `>=`, `==`, `!=`, `&&`, `||`).
            if let Some(&next) = texts.get(index + 1)
                && matches!(
                    (text, next),
                    ("<", "<")
                        | (">", ">")
                        | ("<", "=")
                        | (">", "=")
                        | ("=", "=")
                        | ("!", "=")
                        | ("&", "&")
                        | ("|", "|")
                )
            {
                expect_operand = true;
                index += 2;
                continue;
            }
            // Single-token binary operators (never `=` assignment, never `->`, never `++`/`--`).
            if matches!(
                text,
                "+" | "-" | "*" | "/" | "%" | "<" | ">" | "&" | "|" | "^"
            ) {
                if matches!(text, "+" | "-") && is_step_at(&texts, Some(tokens), index) {
                    return false;
                }
                if text == "-" && texts.get(index + 1) == Some(&">") {
                    return false;
                }
                if texts.get(index + 1) == Some(&"=") {
                    return false;
                }
                expect_operand = true;
                index += 1;
                continue;
            }
            return false;
        }
    }
    !expect_operand && depth == 0
}

/// Card **W44-INDIRECT-CALL-ARGUMENT-ACCESS**: one whole call actual that is a
/// scalar value carrying at least one typed scalar access — the value walker
/// of [`typed_scalar_statement`], unchanged, over the actual alone. `None` for
/// an unreadable function, an empty actual, a `{ } ; ,`, a call, a unary `&`,
/// an increment, an assignment, a pointer-valued name or no access at all.
/// The plan's bases carry exactly the typed route's dereference obligation.
pub(crate) fn typed_scalar_value(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<TypedScalarPlan> {
    typed_scalar_value_inner(texts, None, model, types)
}

/// Card **TOKENIZER-STEP-ADJACENCY-OTHER-READERS**: [`typed_scalar_value`]
/// over the tokens themselves, so `p[i - -1]` is not misread as a step.
pub(crate) fn typed_scalar_value_tokens(
    tokens: &[crate::legacy_c::Token],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<TypedScalarPlan> {
    let texts = tokens
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    typed_scalar_value_inner(&texts, Some(tokens), model, types)
}

/// Card **W45-SUB-OBJECT-STORE-CHAIN**: [`typed_scalar_value`] with an
/// opt-in reader for accesses the single-selection reader refuses (e.g.
/// `W44-INDIRECT-CHAIN-ACCESS` scalar chains on the RHS of a sub-object store).
pub(crate) fn typed_scalar_value_with(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    extension: &AccessExtension<'_>,
) -> Option<TypedScalarPlan> {
    types.variables.as_ref()?;
    if texts.is_empty()
        || texts
            .iter()
            .any(|text| matches!(*text, "{" | "}" | ";" | ","))
    {
        return None;
    }
    let mut plan = TypedScalarPlan::default();
    let accesses =
        typed_operand_expression(texts, None, model, types, &mut plan, false, extension)?;
    (accesses > 0).then_some(plan)
}

fn typed_scalar_value_inner(
    texts: &[&str],
    tokens: Option<&[crate::legacy_c::Token]>,
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<TypedScalarPlan> {
    types.variables.as_ref()?;
    if texts.is_empty()
        || texts
            .iter()
            .any(|text| matches!(*text, "{" | "}" | ";" | ","))
    {
        return None;
    }
    let mut plan = TypedScalarPlan::default();
    let accesses = typed_scalar_expression(texts, tokens, model, types, &mut plan)?;
    (accesses > 0).then_some(plan)
}

/// The statement's own assignment: the index of its top-level `=` and the
/// length of the compound operator before it (0 for `=`, 1 for `+=`, 2 for
/// `<<=`). `None` when there is no assignment at depth 0 or the first `=` at
/// depth 0 belongs to a comparison.
pub(crate) fn statement_assignment(texts: &[&str]) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            "=" if depth == 0 => {
                let next = texts.get(index + 1).copied();
                let previous = index.checked_sub(1).map(|at| texts[at]);
                if next == Some("=") || matches!(previous, Some("=") | Some("!")) {
                    return None;
                }
                return match previous {
                    Some("<") | Some(">") => {
                        let before = index.checked_sub(2).map(|at| texts[at]);
                        (before == previous).then_some((index, 2))
                    }
                    Some("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^") => Some((index, 1)),
                    _ => Some((index, 0)),
                };
            }
            _ => {}
        }
    }
    None
}

/// Whether a statement operates only on declared scalar variables, enumeration
/// constants and numeric literals, with no member access at all.
///
/// This is the zero-access case of the same walker. A statement whose every
/// identifier is a *declared scalar* of this function (or an enumeration
/// constant), carrying no call, no `&`, no `*`, no subscript and no aggregate,
/// can neither create, destroy, alias nor transfer a tracked resource identity:
/// this projection tracks pointer identities only, and a scalar variable is
/// never bound to one. Without this rule the importer models `flag = 1;` as an
/// alias from an unbound place and reports an unresolved alias, which poisons
/// every path through it. O04 needs it because the selected caller's failure
/// arms are reached through exactly such scalar bookkeeping.
///
/// It is deliberately separate from [`scalar_field_noop_pointer_bases`], whose contract
/// (at least one admitted member access) is unchanged.
pub(crate) fn is_scalar_only_noop(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> bool {
    // An empty statement is already a no-op for the importer; requiring at
    // least one token keeps this rule from claiming credit for that path.
    !texts.is_empty() && scalar_statement_accesses(texts, model, types) == Some(0)
}

/// Whether an assignment into a declared scalar variable has a right-hand side
/// that is itself an admitted scalar expression.
///
/// This is [`is_scalar_only_noop`] for the *declaration* form `int flag =
/// FLAG_OFF;`, whose leading type specifiers the statement walker refuses. The
/// destination must be a declared scalar of this function, so the store can
/// neither create nor discard a tracked identity, and the right-hand side must
/// pass the same walker as any other scalar-only statement.
pub(crate) fn is_scalar_initializer(
    destination: &str,
    right: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> bool {
    types.declared(destination) == Some(&DeclaredType::Scalar)
        && !right.is_empty()
        && scalar_statement_accesses(right, model, types) == Some(0)
}

/// Whether an *expression* operand run is admitted by the same walker, with any
/// number of admitted direct member accesses including none.
///
/// Card W4-EXPR-POS reads the six expression positions of `legacy_c` through
/// this entry point (see [`crate::neutral_position`]). It is the union of
/// [`scalar_field_noop_pointer_bases`] and [`is_scalar_only_noop`]'s conditions minus their
/// disjoint access-count requirements: both counts are custody-neutral by the
/// same argument, and an expression position — unlike a statement — has no
/// reason to distinguish them. The empty run is admitted, so that an expression
/// consisting of exactly one admitted neutral call leaves nothing to reject;
/// the caller refuses an empty *expression* before ever reaching here.
pub(crate) fn is_scalar_operand_expression(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> bool {
    scalar_statement_accesses(texts, model, types).is_some()
}

/// Whether one token is a punctuation mark this project's operand rules admit.
///
/// Exactly [`ADMITTED_PUNCTUATION`], read out so that card REACH-GATE's chain
/// walker in [`crate::neutral_position`] uses the *same* set rather than a copy
/// of it: `&`, `*`, `[`, `]`, `{`, `}`, `,` and `;` are absent there, so an
/// address, an indirection, a subscript, an aggregate and the comma operator
/// each refuse in both walkers by one decision, not two.
pub(crate) fn is_admitted_operand_punctuation(text: &str) -> bool {
    ADMITTED_PUNCTUATION.contains(&text)
}

/// Whether `text` is a numeric literal, read out for the same reason as
/// [`is_admitted_operand_punctuation`].
pub(crate) fn is_admitted_numeric_literal(text: &str) -> bool {
    is_numeric_literal(text)
}

/// The shared walker: `Some(count)` when every token of the statement is
/// admitted, counting admitted direct member accesses; `None` on any refusal.
fn scalar_statement_accesses(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<usize> {
    types.variables.as_ref()?;
    if texts
        .iter()
        .any(|text| matches!(*text, "&" | "*" | "[" | "]" | "{" | "}" | "," | ";"))
    {
        return None;
    }
    let mut accesses = 0usize;
    let mut cursor = 0usize;
    while cursor < texts.len() {
        let text = texts[cursor];
        if is_name(text) {
            let arrow = texts.get(cursor + 1) == Some(&"-") && texts.get(cursor + 2) == Some(&">");
            let dot = texts.get(cursor + 1) == Some(&".");
            if arrow || dot {
                let field_index = if arrow { cursor + 3 } else { cursor + 2 };
                let field = texts
                    .get(field_index)
                    .copied()
                    .filter(|field| is_name(field))?;
                // Premise 8: a base the projection may bind can hold a
                // released, escaped or reallocated identity, and a read
                // through it is not something this rule may neutralize.
                if types.bound.contains(text) {
                    return None;
                }
                let tag = match (types.declared(text), arrow) {
                    (Some(DeclaredType::RecordPointer(tag)), true) => tag,
                    (Some(DeclaredType::Record(tag)), false) => tag,
                    _ => return None,
                };
                if !model.scalar_field(tag, field) {
                    return None;
                }
                // The access must not continue into another member, a
                // subscript or a call.
                match texts.get(field_index + 1) {
                    Some(&".") | Some(&"[") | Some(&"(") => return None,
                    Some(&"-") if texts.get(field_index + 2) == Some(&">") => return None,
                    _ => {}
                }
                accesses += 1;
                cursor = field_index + 1;
                continue;
            }
            // A remaining identifier must be an enumeration constant or a
            // declared scalar variable. Type names, casts and every
            // pointer-valued operand reject here.
            if model.enum_constants.contains(text) {
                cursor += 1;
                continue;
            }
            if types.declared(text) != Some(&DeclaredType::Scalar) {
                return None;
            }
            cursor += 1;
            continue;
        }
        if is_numeric_literal(text) {
            cursor += 1;
            continue;
        }
        if text == "-" && texts.get(cursor + 1) == Some(&">") {
            // An arrow whose base this reader did not admit.
            return None;
        }
        if !ADMITTED_PUNCTUATION.contains(&text) {
            return None;
        }
        cursor += 1;
    }
    Some(accesses)
}

/// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: the integer class of one
/// specifier list — signedness and conversion rank (`char` 1, `short` 2,
/// `int` 3, `long` 4, `long long` 5) — resolved through this unit's typedefs
/// exactly as [`TypedAccessModel::classify_specifiers`] resolves them.
///
/// `None` for everything else: a floating, `_Bool`, enumeration, pointer,
/// record, `volatile` or `_Atomic` type, a plain `char` (whose signedness is
/// implementation-defined), and every name this reader does not resolve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IntegerClass {
    pub(crate) signed: bool,
    pub(crate) rank: u8,
}

impl TypedAccessModel {
    pub(crate) fn integer_class(&self, specifiers: &[&str]) -> Option<IntegerClass> {
        self.integer_class_at(specifiers, 0)
    }

    fn integer_class_at(&self, specifiers: &[&str], depth: usize) -> Option<IntegerClass> {
        if specifiers
            .iter()
            .any(|text| REJECTING_QUALIFIERS.contains(text))
        {
            return None;
        }
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        if let [name] = core.as_slice()
            && is_name(name)
            && !ARITHMETIC_KEYWORDS.contains(name)
        {
            if depth >= TYPEDEF_DEPTH_LIMIT {
                return None;
            }
            return match self.typedefs.get(*name) {
                Some(Some(TypedefTarget::Specifiers(target))) => {
                    let target = target.iter().map(String::as_str).collect::<Vec<_>>();
                    self.integer_class_at(&target, depth + 1)
                }
                _ => None,
            };
        }
        if core.is_empty()
            || !core.iter().all(|text| {
                matches!(
                    *text,
                    "char" | "short" | "int" | "long" | "signed" | "unsigned"
                )
            })
        {
            return None;
        }
        let count = |word: &str| core.iter().filter(|text| **text == word).count();
        let unsigned = count("unsigned");
        let signed = count("signed");
        if unsigned + signed > 1 {
            return None;
        }
        let rank = match (count("char"), count("short"), count("long"), count("int")) {
            (1, 0, 0, 0) if unsigned + signed == 1 => 1,
            (0, 1, 0, 0 | 1) => 2,
            (0, 0, 0, 0 | 1) => 3,
            (0, 0, 1, 0 | 1) => 4,
            (0, 0, 2, 0 | 1) => 5,
            _ => return None,
        };
        Some(IntegerClass {
            signed: unsigned == 0,
            rank,
        })
    }
}

/// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: one declarator of a function's
/// formals or locals, as read by the same total-or-reject reader
/// [`FunctionTypes::read`] uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeclaratorFact {
    pub(crate) specifiers: Vec<String>,
    pub(crate) name: String,
    pub(crate) stars: usize,
    pub(crate) dimensions: usize,
}

/// Every named declarator of one function's parameter list and body, or
/// `None` exactly where [`FunctionTypes::read`] would refuse the function.
/// It walks the same statements with the same helpers; it classifies
/// nothing, so no existing answer of this module changes.
pub(crate) fn declarator_facts(parameters: &[&str], body: &[&str]) -> Option<Vec<DeclaratorFact>> {
    let mut facts = Vec::new();
    let mut push = |specifiers: &[&str], declarator: Declarator| {
        if let Some(name) = declarator.name {
            facts.push(DeclaratorFact {
                specifiers: specifiers.iter().map(|text| (*text).to_owned()).collect(),
                name,
                stars: declarator.stars,
                dimensions: declarator.dimensions,
            });
        }
    };
    // Card CG11-FUNCTION-POINTER-PARAMETER-CLOSURE: align parameter-list
    // reading with `read_parameters` so a function-pointer formal
    // `SPEC+ ( * NAME ) ( P )` stays opaque/unadmitted (omitted from `facts`)
    // without aborting the reading of sibling formals. Any other parenthesised
    // parameter or stray `.` still refuses fail-closed (`None`).
    let parameters = crate::variadic_tail::named_parameters(parameters);
    if parameters
        .iter()
        .any(|text| matches!(*text, "{" | "}" | ";" | "="))
    {
        return None;
    }
    if !(parameters.is_empty() || parameters == ["void"]) {
        for group in parameter_groups(parameters) {
            if group.iter().any(|text| matches!(*text, "(" | ")")) {
                function_pointer_declarator(group)?;
                continue;
            }
            if group.contains(&".") {
                return None;
            }
            let (specifiers, declarator) = split_declarator(group)?;
            push(&specifiers, declarator);
        }
    }
    for start in 0..body.len() {
        if start > 0 && !matches!(body[start - 1], "{" | "}" | ";" | "(" | ":") {
            continue;
        }
        if !is_declaration_candidate(body, start) {
            continue;
        }
        let end = statement_end(body, start)?;
        let mut groups = split_top_level(&body[start..end], ",").into_iter();
        let first = truncate_at_initializer(&groups.next()?);
        if unreadable_declarator_token(&first).is_some() {
            return None;
        }
        let (specifiers, declarator) = split_declarator(&first)?;
        push(&specifiers, declarator);
        for group in groups {
            let group = truncate_at_initializer(&group);
            if unreadable_declarator_token(&group).is_some() {
                return None;
            }
            push(&specifiers, read_declarator(&group)?);
        }
    }
    Some(facts)
}

/// Card **W44-COLLECTION-ALLOCATION**: whether a specifier list names a type
/// that cannot be variably modified, read through this unit's typedefs.
///
/// Only an ordinary identifier with block or prototype scope may have a
/// variably modified type (C11 6.7.6.2p2), and a member may not (6.7.2.1p9).
/// So an arithmetic type, `void`, a tagged `struct`/`union`/`enum`, and a
/// typedef resolving to one of these — including a typedef that defines an
/// aggregate — never is. [`TypedAccessModel::read_typedefs`] reads every
/// typedef of the unit, block-scope ones included, and records an array,
/// pointer, function or disagreeing typedef unresolved, so a block-scope VLA
/// typedef (and anything defined through one) answers `false` here, as does
/// every name the reader does not resolve. `volatile`, `_Atomic` and a
/// `typedef` storage class are refused to stay inside the reader's own
/// committed forms. Consulted only by [`crate::sizeof_operand`].
impl TypedAccessModel {
    pub(crate) fn never_variably_modified(&self, specifiers: &[&str]) -> bool {
        self.never_variably_modified_at(specifiers, 0)
    }

    fn never_variably_modified_at(&self, specifiers: &[&str], depth: usize) -> bool {
        if specifiers
            .iter()
            .any(|text| REJECTING_QUALIFIERS.contains(text) || *text == "typedef")
        {
            return false;
        }
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        match core.as_slice() {
            ["struct" | "union" | "enum", tag] => is_name(tag),
            [name] if is_name(name) => {
                if depth >= TYPEDEF_DEPTH_LIMIT {
                    return false;
                }
                match self.typedefs.get(*name) {
                    Some(Some(TypedefTarget::Specifiers(target))) => {
                        let target = target.iter().map(String::as_str).collect::<Vec<_>>();
                        self.never_variably_modified_at(&target, depth + 1)
                    }
                    Some(Some(TypedefTarget::Aggregate(head))) => matches!(
                        head.split(' ').next(),
                        Some("struct") | Some("union") | Some("enum")
                    ),
                    Some(Some(TypedefTarget::AnonymousStruct(_))) => true,
                    // AG1-INDIRECT-MEMBER-ACCESS (rule 61) hook: a name whose
                    // every typedef declaration names one struct (a forward
                    // and a defining declaration the table above cannot
                    // compare) is a struct type, never variably modified.
                    Some(None) => self.struct_alias_tag(name).is_some(),
                    _ => false,
                }
            }
            rest => {
                !rest.is_empty()
                    && rest
                        .iter()
                        .all(|text| ARITHMETIC_KEYWORDS.contains(text) || *text == "void")
            }
        }
    }
}

/// Card **W45-RETURN-EXPRESSION-FAMILIES**: whether `specifiers` name a
/// **scalar value type** — an arithmetic or enumeration type, or a typedef
/// this reader resolves to one — with no pointer level. It is
/// [`TypedAccessModel::classify_specifiers`]' `Scalar` class plus one reading
/// that class deliberately leaves `Opaque`: an enumeration a typedef itself
/// defines (`typedef enum { … } rd_kafka_resp_err_t;`), whose head is read
/// rather than assumed. A `struct`/`union` a typedef defines, a pointer
/// typedef, an unresolved or disagreeing name, `void`, `volatile` and
/// `_Atomic` all answer `false`. Consulted only by
/// [`crate::legacy_c::return_family`], for the declared result of the
/// function whose `return` it decides.
impl TypedAccessModel {
    pub(crate) fn is_scalar_value_type(&self, specifiers: &[&str]) -> bool {
        self.scalar_value_type_at(specifiers, 0)
    }

    fn scalar_value_type_at(&self, specifiers: &[&str], depth: usize) -> bool {
        if self.classify_specifiers(specifiers, depth) == DeclaredType::Scalar {
            return true;
        }
        if specifiers
            .iter()
            .any(|text| REJECTING_QUALIFIERS.contains(text) || *text == "typedef")
        {
            return false;
        }
        let core = specifiers
            .iter()
            .copied()
            .filter(|text| !IGNORED_SPECIFIERS.contains(text))
            .collect::<Vec<_>>();
        let [name] = core.as_slice() else {
            return false;
        };
        if !is_name(name) || depth >= TYPEDEF_DEPTH_LIMIT {
            return false;
        }
        match self.typedefs.get(*name) {
            Some(Some(TypedefTarget::Aggregate(head))) => head.split(' ').next() == Some("enum"),
            Some(Some(TypedefTarget::Specifiers(target))) => {
                let target = target.iter().map(String::as_str).collect::<Vec<_>>();
                self.scalar_value_type_at(&target, depth + 1)
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Split like the importer's own tokenizer: identifiers, numbers and one
    /// character per punctuation token, so `->` is `-` followed by `>`.
    fn texts(source: &str) -> Vec<&str> {
        let bytes = source.as_bytes();
        let mut tokens = Vec::new();
        let mut cursor = 0;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if byte.is_ascii_whitespace() {
                cursor += 1;
            } else if byte.is_ascii_alphabetic() || byte == b'_' {
                let start = cursor;
                while cursor < bytes.len()
                    && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'_')
                {
                    cursor += 1;
                }
                tokens.push(&source[start..cursor]);
            } else if byte.is_ascii_digit() {
                let start = cursor;
                while cursor < bytes.len() && bytes[cursor].is_ascii_alphanumeric() {
                    cursor += 1;
                }
                tokens.push(&source[start..cursor]);
            } else {
                tokens.push(&source[cursor..cursor + 1]);
                cursor += 1;
            }
        }
        tokens
    }

    fn model(source: &str) -> TypedAccessModel {
        let tokens = texts(source);
        TypedAccessModel::read(&tokens)
    }

    /// Card **ALIAS-AGGREGATE**: the opaque-member class admits the literal
    /// one-token `void` specifier list with exactly one star, and nothing else.
    /// Every neighbouring spelling is asserted refused in the same record, so
    /// the class cannot widen by accident.
    #[test]
    fn only_the_exact_void_star_spelling_is_an_opaque_pointer_member() {
        let model = model(
            "typedef void * handle ; \
             struct r { void * plain ; const void * ro ; volatile void * vol ; \
             void * * deep ; void * arr [ 4 ] ; handle aliased ; \
             struct q * typed ; int flag ; } ;",
        );
        assert!(model.void_pointer_field("r", "plain"));
        for field in ["ro", "vol", "deep", "arr", "aliased", "typed", "flag"] {
            assert!(!model.void_pointer_field("r", field), "{field}");
        }
        // The three classes are disjoint on every member of the record.
        for field in [
            "plain", "ro", "vol", "deep", "arr", "aliased", "typed", "flag",
        ] {
            let classes = usize::from(model.scalar_field("r", field))
                + usize::from(model.single_pointer_field("r", field))
                + usize::from(model.void_pointer_field("r", field));
            assert!(classes <= 1, "{field} is in {classes} classes");
        }
        assert!(model.single_pointer_field("r", "typed"));
        assert!(model.scalar_field("r", "flag"));
    }

    /// An opaque member of a record this reader refuses — a `union`, a
    /// multiply-defined tag or an incomplete body — is not admitted either.
    #[test]
    fn an_opaque_member_of_a_refused_record_is_not_admitted() {
        assert!(!model("union r { void * plain ; } ;").void_pointer_field("r", "plain"));
        assert!(
            !model("struct r { void * plain ; } ; struct r { void * plain ; } ;")
                .void_pointer_field("r", "plain")
        );
        assert!(
            !model("struct r { void * plain ; int bits : 3 ; } ;").void_pointer_field("r", "plain")
        );
    }

    #[test]
    fn a_scalar_member_of_a_complete_struct_is_read() {
        let model = model("struct r { int a ; struct q * p ; char b ; } ;");
        assert!(model.scalar_field("r", "a"));
        assert!(model.scalar_field("r", "b"));
        assert!(!model.scalar_field("r", "p"));
    }

    #[test]
    fn a_union_tag_is_never_admitted() {
        let model = model("union u { int a ; void * p ; } ;");
        assert!(!model.scalar_field("u", "a"));
    }

    #[test]
    fn a_bitfield_refuses_the_whole_record() {
        let model = model("struct r { int a ; unsigned b : 1 ; } ;");
        assert!(!model.scalar_field("r", "a"));
    }

    #[test]
    fn a_nested_anonymous_aggregate_refuses_the_whole_record() {
        let model = model("struct r { int a ; union { int x ; void * p ; } ; } ;");
        assert!(!model.scalar_field("r", "a"));
    }

    /// Card FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS (amends the former
    /// `a_function_pointer_member_refuses_the_whole_record`): a member that is
    /// exactly a function-pointer declarator joins no class, and every other
    /// member is read as in the same record without it.
    #[test]
    fn a_function_pointer_member_joins_no_class_and_the_rest_is_read() {
        let with = model(
            "struct r { int a ; void ( * f ) ( int , void ( * g ) ( void ) ) ; \
             struct q * p ; void * v ; struct q s ; } ;",
        );
        let without = model("struct r { int a ; struct q * p ; void * v ; struct q s ; } ;");
        for field in ["a", "p", "v", "s", "f", "g"] {
            assert_eq!(
                with.scalar_field("r", field),
                without.scalar_field("r", field),
                "{field}"
            );
            assert_eq!(
                with.borrowable_field("r", field),
                without.borrowable_field("r", field),
                "{field}"
            );
            assert_eq!(
                with.single_pointer_field("r", field),
                without.single_pointer_field("r", field),
                "{field}"
            );
            assert_eq!(
                with.void_pointer_field("r", field),
                without.void_pointer_field("r", field),
                "{field}"
            );
            assert_eq!(
                with.addressable_field("r", field),
                without.addressable_field("r", field),
                "{field}"
            );
            assert_eq!(
                with.record_pointer_field("r", field),
                without.record_pointer_field("r", field),
                "{field}"
            );
        }
        assert!(with.scalar_field("r", "a"));
        assert_eq!(with.record_pointer_field("r", "p"), Some("q"));
        assert!(with.record_definition_is_complete("r"));
        // Rule 5g's flow-refusing store keeps its domain of records read with
        // every member.
        assert!(!with.scalar_field_of_a_fully_read_record("r", "a"));
        assert!(without.scalar_field_of_a_fully_read_record("r", "a"));
        // The function pointer itself is in no value/store class: every
        // non-truth-test access keeps its refusal.
        assert!(!with.borrowable_field("r", "f"));
        assert!(!with.addressable_field("r", "f"));
        // Card AG3-FUNCTION-POINTER-MEMBER-TEST: it joins only
        // `function_pointer_field`, for condition truth/NULL tests.
        assert!(with.function_pointer_field("r", "f"));
        assert!(!with.function_pointer_field("r", "a"));
        assert!(!with.function_pointer_field("r", "p"));
        assert!(!with.function_pointer_field("r", "v"));
        assert!(!with.function_pointer_field("r", "s"));
        assert!(!with.function_pointer_field("r", "g"));
    }

    #[test]
    fn function_pointer_field_class_handles_typedefs_and_refuses_qualifiers() {
        let m = model(
            "typedef int ( * cb_t ) ( void * ) ; \
             typedef volatile int ( * vcb_t ) ( void * ) ; \
             typedef int ( * conflict_t ) ( int ) ; \
             typedef int conflict_t ; \
             struct s { \
                 void ( * direct ) ( int ) ; \
                 cb_t td ; \
                 const cb_t ctd ; \
                 volatile void ( * vdirect ) ( int ) ; \
                 _Atomic void ( * adirect ) ( int ) ; \
                 volatile cb_t vtd ; \
                 _Atomic cb_t atd ; \
                 vcb_t vtypedef ; \
                 conflict_t c ; \
                 int scalar ; \
             } ; \
             union u { void ( * cb ) ( int ) ; } ; \
             struct dup { void ( * cb ) ( int ) ; } ; \
             struct dup { void ( * cb ) ( int ) ; } ;",
        );
        for ok in ["direct", "td", "ctd"] {
            assert!(m.function_pointer_field("s", ok), "{ok}");
            assert!(!m.borrowable_field("s", ok), "{ok}");
            assert!(!m.scalar_field("s", ok), "{ok}");
            assert!(!m.single_pointer_field("s", ok), "{ok}");
            assert!(!m.addressable_field("s", ok), "{ok}");
        }
        for bad in [
            "vdirect", "adirect", "vtd", "atd", "vtypedef", "c", "scalar",
        ] {
            assert!(!m.function_pointer_field("s", bad), "{bad}");
        }
        assert!(!m.function_pointer_field("u", "cb"));
        assert!(!m.function_pointer_field("dup", "cb"));
    }

    /// Every other parenthesised member declaration still refuses the whole
    /// record, as does any `{`, `}`, `:` or `=` beside a function pointer.
    #[test]
    fn any_other_parenthesised_member_still_refuses_the_whole_record() {
        for member in [
            "int ( * f [ 2 ] ) ( void ) ;",
            "int ( * * f ) ( void ) ;",
            "int ( * const f ) ( void ) ;",
            "int ( * f ) ( void ) , b ;",
            "int ( f ) ;",
            "int ( * f ) ;",
            "int ( * f ) ( void ) [ 2 ] ;",
            "int x __attribute__ ( ( aligned ( 8 ) ) ) ;",
            "void ( * f ) ( int ) ; unsigned b : 1 ;",
            "void ( * f ) ( int ) ; union { int x ; } ;",
        ] {
            let model = model(&format!("struct r {{ int a ; {member} }} ;"));
            assert!(!model.scalar_field("r", "a"), "{member}");
            assert!(!model.record_definition_is_complete("r"), "{member}");
        }
    }

    /// The census's `refused_on` is the reader's own answer.
    #[test]
    fn the_record_body_refusal_is_the_readers_answer() {
        let body = |source: &'static str| texts(source);
        assert_eq!(
            record_body_refusal(&body("int a ; void ( * f ) ( int ) ;")),
            None
        );
        assert_eq!(
            record_body_refusal(&body("int a ; int ( * f [ 2 ] ) ( void ) ;")),
            Some("(")
        );
        assert_eq!(
            record_body_refusal(&body("void ( * f ) ( int ) ; int b : 1 ;")),
            Some(":")
        );
    }

    /// A function-pointer formal is a name of no committed type; the
    /// function's other declarations are read.
    #[test]
    fn a_function_pointer_formal_is_opaque_and_the_function_is_read() {
        let model = model("struct r { int a ; } ;");
        let types = types(
            &model,
            "struct r * p , void ( * cb ) ( struct r * , int ( * g ) ( void ) ) , int n",
            "int t ; t = n ; p -> a = t ;",
        );
        assert!(types.is_readable());
        assert_eq!(types.declared("cb"), Some(&DeclaredType::Opaque));
        assert_eq!(types.scalar_element("cb"), None);
        assert_eq!(
            types.declared("p"),
            Some(&DeclaredType::RecordPointer("r".into()))
        );
        assert_eq!(types.declared("n"), Some(&DeclaredType::Scalar));
        assert_eq!(types.declared("t"), Some(&DeclaredType::Scalar));
        // The inner parameter name of the function pointer declares nothing.
        assert_eq!(types.declared("g"), None);
    }

    /// Rule 5g's flow-refusing store keeps its domain: a function read past a
    /// function-pointer formal, or a record read past a function-pointer
    /// member, is outside it, so the statement keeps its base route order.
    #[test]
    fn rule_5g_keeps_its_domain_of_fully_read_declarations() {
        let model = model("struct r { int a ; } ; struct s { int a ; void ( * f ) ( void ) ; } ;");
        let statement = texts("p -> a = 1");
        let plain = types(&model, "struct r * p", "p = g ( ) ; p -> a = 1 ;");
        assert!(plain.may_bind("p"));
        assert_eq!(
            scalar_member_store_base(&statement, &model, &plain),
            Some("p")
        );
        let with_formal = types(
            &model,
            "struct r * p , void ( * cb ) ( void )",
            "p = g ( ) ; p -> a = 1 ;",
        );
        assert!(with_formal.is_readable());
        assert_eq!(
            scalar_member_store_base(&statement, &model, &with_formal),
            None
        );
        let with_member = types(&model, "struct s * p", "p = g ( ) ; p -> a = 1 ;");
        assert!(model.scalar_field("s", "a"));
        assert_eq!(
            scalar_member_store_base(&statement, &model, &with_member),
            None
        );
    }

    /// Every other parenthesised formal still refuses the function.
    #[test]
    fn any_other_parenthesised_formal_still_refuses_the_function() {
        let model = model("struct r { int a ; } ;");
        for parameters in [
            "struct r * p , int ( * cb [ 2 ] ) ( void )",
            "struct r * p , int ( * * cb ) ( void )",
            "struct r * p , int ( cb )",
            "struct r * p , int ( * cb ) ( int x = 1 )",
        ] {
            let types = types(&model, parameters, "p -> a = 1 ;");
            assert!(!types.is_readable(), "{parameters}");
        }
    }

    /// Card **CG11-FUNCTION-POINTER-PARAMETER-CLOSURE**: a variadic
    /// function-pointer formal (`int (*log)(const char *, ...)`) and
    /// `declarator_facts` keep sibling formals readable while leaving the
    /// function-pointer formal opaque/unadmitted.
    #[test]
    fn cg11_variadic_fp_formal_and_declarator_facts_preserve_siblings() {
        let model = model("struct r { int a ; } ;");
        let fn_types = types(
            &model,
            "struct r * p , int ( * log ) ( const char * fmt , . . . )",
            "p -> a = 1 ;",
        );
        assert!(fn_types.is_readable());
        assert_eq!(
            fn_types.declared("p"),
            Some(&DeclaredType::RecordPointer("r".into()))
        );
        assert_eq!(fn_types.declared("log"), Some(&DeclaredType::Opaque));

        // Stray `.` in a non-fp formal still refuses.
        let stray_dot = types(&model, "struct r * p , int a . b", "p -> a = 1 ;");
        assert!(!stray_dot.is_readable());

        // `declarator_facts` reads sibling formals before and after a fp formal
        // without admitting the fp formal itself, and refuses malformed shapes.
        for params in [
            "struct r * s , void ( * g ) ( void )",
            "int ( * cb ) ( int , void * ) , struct r * s",
            "struct r * s , int ( * log ) ( const char * fmt , . . . )",
        ] {
            let facts = declarator_facts(&texts(params), &[]).expect(params);
            assert_eq!(facts.len(), 1, "{params}");
            assert_eq!(facts[0].name, "s", "{params}");
            assert_eq!(facts[0].stars, 1, "{params}");
        }
        assert!(
            declarator_facts(&texts("struct r * s , int ( * cb [ 2 ] ) ( void )"), &[]).is_none()
        );
        assert!(declarator_facts(&texts("struct r * s , int a . b"), &[]).is_none());
    }

    #[test]
    fn a_volatile_or_atomic_member_is_not_scalar() {
        let model = model("struct r { volatile int a ; _Atomic int b ; int c ; } ;");
        assert!(!model.scalar_field("r", "a"));
        assert!(!model.scalar_field("r", "b"));
        assert!(model.scalar_field("r", "c"));
    }

    #[test]
    fn an_array_member_is_not_scalar() {
        let model = model("struct r { char n [ 8 ] ; int a ; } ;");
        assert!(!model.scalar_field("r", "n"));
        assert!(model.scalar_field("r", "a"));
    }

    #[test]
    fn two_definitions_of_one_tag_refuse_it() {
        let model = model("struct r { int a ; } ; struct r { int a ; } ;");
        assert!(!model.scalar_field("r", "a"));
    }

    #[test]
    fn a_scalar_typedef_resolves_but_a_pointer_typedef_does_not() {
        let model = model(
            "typedef unsigned long u64 ; typedef u64 alias ; typedef void * handle ; \
             struct r { alias a ; handle h ; } ;",
        );
        assert!(model.scalar_field("r", "a"));
        assert!(!model.scalar_field("r", "h"));
    }

    #[test]
    fn rule_68_reads_a_member_through_an_agreeing_pointer_typedef() {
        let model = model(
            "typedef char * sds ; typedef char * sds ; typedef struct q * qp ; struct q { int a ; } ; \
             typedef void * handle ; typedef char * const fixed ; typedef char * twice ; \
             typedef int * twice ; typedef char * * deep ; \
             struct r { sds s ; qp q ; handle h ; fixed f ; twice t ; deep d ; sds * ps ; volatile sds v ; sds arr [ 2 ] ; } ;",
        );
        assert!(model.single_pointer_field("r", "s"));
        assert!(model.borrowable_field("r", "s"));
        assert!(model.single_pointer_field("r", "q"));
        // Card W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS: a record-pointer
        // typedef member (`typedef struct q * qp; qp q;`) also populates
        // `record_pointer_fields` so chains can step through it.
        assert_eq!(model.record_pointer_field("r", "q"), Some("q"));
        for field in ["h", "f", "t", "d", "ps", "v", "arr"] {
            assert!(!model.single_pointer_field("r", field), "{field}");
            assert!(!model.scalar_field("r", field), "{field}");
        }
        assert!(!model.borrowable_field("r", "h"));
    }

    #[test]
    fn ag1_pointer_typedef_member_reads_chained_pointer_typedef_and_defining_enum_pointers() {
        let model = model(
            "typedef char * cfl_sds_t ; \
             typedef cfl_sds_t alias_sds_t ; \
             typedef cfl_sds_t * ptr_to_sds_t ; \
             typedef volatile cfl_sds_t vol_sds_t ; \
             typedef enum { ACK_ACCEPT , ACK_RELEASE } ack_t ; \
             typedef enum named_e { N_A , N_B } named_ack_t ; \
             typedef ack_t alias_ack_t ; \
             typedef ack_t * ack_ptr_t ; \
             typedef volatile ack_t vol_ack_t ; \
             typedef enum { D_A } disagree_e ; typedef int disagree_e ; \
             typedef cyc_b cyc_a ; typedef cyc_a cyc_b ; \
             typedef int ( * fn_t ) ( int ) ; \
             typedef struct { int x ; } anon_s_t ; \
             struct r { \
                 cfl_sds_t name ; \
                 alias_sds_t alias_name ; \
                 ack_t * types ; \
                 const ack_t * ctypes ; \
                 named_ack_t * ntypes ; \
                 alias_ack_t * atypes ; \
                 ack_ptr_t ptypes ; \
                 ack_t * * p_types ; \
                 ack_t val_ack ; \
                 volatile ack_t * v_types ; \
                 ack_t * volatile cv_types ; \
                 vol_ack_t * va_types ; \
                 ack_t * arr_types [ 4 ] ; \
                 ptr_to_sds_t pp_sds ; \
                 vol_sds_t v_sds ; \
                 disagree_e * d_types ; \
                 cyc_a * c_types ; \
                 cyc_a c_val ; \
                 fn_t cb ; \
                 fn_t * p_cb ; \
                 anon_s_t * s_ptr ; \
             } ;",
        );
        // Admitted single-pointer members: direct & chained pointer typedefs,
        // pointer typedef to defining-typedef enum, pointers to untagged,
        // tagged, const, and chained defining-typedef enums, and (card
        // W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS) pointers to anonymous
        // defining-typedef structs (`anon_s_t * s_ptr`).
        for field in [
            "name",
            "alias_name",
            "types",
            "ctypes",
            "ntypes",
            "atypes",
            "ptypes",
            "s_ptr",
        ] {
            assert!(model.single_pointer_field("r", field), "{field}");
            assert!(model.borrowable_field("r", field), "{field}");
            assert!(!model.scalar_field("r", field), "{field}");
        }
        // Refused fail-closed: pointer-to-pointer, non-pointer enum value,
        // volatile (on member or in typedef chain), array, pointer-to-pointer
        // typedef, disagreeing typedef, cyclic typedef, and function-pointer
        // typedef.
        for field in [
            "p_types",
            "val_ack",
            "v_types",
            "cv_types",
            "va_types",
            "arr_types",
            "pp_sds",
            "v_sds",
            "d_types",
            "c_types",
            "c_val",
            "cb",
            "p_cb",
        ] {
            assert!(!model.single_pointer_field("r", field), "{field}");
        }
    }

    #[test]
    fn enumeration_constants_are_collected() {
        let model = model("enum e { E_A , E_B = 3 , E_C } ;");
        assert!(model.enum_constants.contains("E_A"));
        assert!(model.enum_constants.contains("E_B"));
        assert!(model.enum_constants.contains("E_C"));
    }

    fn types(model: &TypedAccessModel, parameters: &str, body: &str) -> FunctionTypes {
        FunctionTypes::read(
            model,
            &texts(parameters),
            &texts(body),
            &BTreeSet::from(["protected".to_owned()]),
        )
    }

    #[test]
    fn a_pointer_formal_and_a_scalar_local_are_typed() {
        let model = model("struct r { int a ; } ;");
        let types = types(&model, "struct r * p , int n", "int t ; t = n ;");
        assert_eq!(
            types.declared("p"),
            Some(&DeclaredType::RecordPointer("r".into()))
        );
        assert_eq!(types.declared("n"), Some(&DeclaredType::Scalar));
        assert_eq!(types.declared("t"), Some(&DeclaredType::Scalar));
    }

    #[test]
    fn an_unreadable_local_declaration_refuses_the_whole_function() {
        let model = model("struct r { int a ; } ;");
        let types = types(
            &model,
            "struct r * p",
            "void ( * cb ) ( int ) ; p -> a = 1 ;",
        );
        assert!(types.variables.is_none());
    }

    #[test]
    fn a_shadowing_redeclaration_of_a_different_type_makes_the_name_unusable() {
        let model = model("struct r { int a ; } ; struct s { void * a ; } ;");
        let types = types(&model, "struct r * p", "{ struct s * p ; }");
        assert_eq!(types.declared("p"), Some(&DeclaredType::Opaque));
    }

    #[test]
    fn a_for_loop_declaration_is_read_like_any_other() {
        let model = model("struct r { int a ; } ;");
        let types = types(
            &model,
            "struct r * p",
            "for ( int i = 0 ; i < 2 ; i ++ ) { }",
        );
        assert_eq!(types.declared("i"), Some(&DeclaredType::Scalar));
    }

    fn admits(records: &str, parameters: &str, body: &str, statement: &str) -> bool {
        let model = model(records);
        let types = types(&model, parameters, body);
        scalar_field_noop_pointer_bases(&texts(statement), &model, &types).is_some()
    }

    const R: &str = "struct r { int a ; int b ; struct q * p ; } ; struct q { int a ; } ;";

    #[test]
    fn a_direct_scalar_field_store_is_admitted() {
        assert!(admits(R, "struct r * s , int n", "", "s -> a = 1"));
        assert!(admits(R, "struct r * s , int n", "", "s -> a = n"));
        assert!(admits(R, "struct r * s , int n", "", "s -> a = s -> b + 1"));
    }

    #[test]
    fn a_direct_record_value_field_store_is_admitted() {
        assert!(admits(R, "int n", "struct r v ;", "v . a = n"));
    }

    #[test]
    fn a_pointer_field_a_chain_and_a_subscript_are_refused() {
        assert!(!admits(R, "struct r * s", "", "s -> p = 0"));
        assert!(!admits(R, "struct r * s", "", "s -> p -> a = 1"));
        assert!(!admits(R, "struct r * s , int i", "", "s -> a = i [ 0 ]"));
    }

    #[test]
    fn an_address_escape_and_a_dereference_are_refused() {
        assert!(!admits(R, "struct r * s , int * o", "", "o = & s -> a"));
        assert!(!admits(R, "struct r * s , int * o", "", "* o = s -> a"));
    }

    #[test]
    fn a_cast_operand_is_refused() {
        assert!(!admits(
            R,
            "struct r * s , int n",
            "",
            "s -> a = ( long ) n"
        ));
    }

    #[test]
    fn a_statement_with_no_access_is_not_this_rule() {
        assert!(!admits(R, "int n", "", "n = 1"));
    }

    #[test]
    fn an_undeclared_base_is_refused() {
        assert!(!admits(R, "int n", "", "s -> a = 1"));
    }

    #[test]
    fn a_compound_assignment_and_a_scalar_destination_are_admitted() {
        assert!(admits(R, "struct r * s", "", "s -> a += 1"));
        assert!(admits(R, "struct r * s , int n", "", "n = s -> a"));
    }

    #[test]
    fn a_base_the_projection_may_bind_is_refused() {
        // Written, address-taken, incremented, or handed to a call: each is a
        // way the projection can come to hold a released identity for the name.
        for body in [
            "s = 0 ;",
            "t = & s ;",
            "s ++ ;",
            "s -= 1 ;",
            "release ( s ) ;",
            "release ( wrap ( s ) ) ;",
        ] {
            assert!(
                !admits(R, "struct r * s", body, "s -> a = 1"),
                "a base bound by `{body}` must be refused"
            );
        }
        // A protected formal is bound at entry by the contract in force.
        let model = model(R);
        let types = FunctionTypes::read(
            &model,
            &texts("struct r * protected"),
            &texts(""),
            &BTreeSet::from(["protected".to_owned()]),
        );
        assert!(
            scalar_field_noop_pointer_bases(&texts("protected -> a = 1"), &model, &types).is_none()
        );
    }

    #[test]
    fn a_bound_base_has_a_separate_exact_scalar_store_route() {
        let model = model(R);
        let types = FunctionTypes::read(
            &model,
            &texts("struct r * s , int n"),
            &texts("s = make ( ) ;"),
            &BTreeSet::new(),
        );
        assert_eq!(
            scalar_member_store_base(&texts("s -> a = n + 1"), &model, &types),
            Some("s")
        );
        for refused in [
            "s -> p = n",
            "s -> a += n",
            "s -> a = s -> a",
            "s -> a = n [ 0 ]",
            "s -> a = * n",
            "s -> a = n ++",
            "s -> a = ( n = 1 )",
        ] {
            assert_eq!(
                scalar_member_store_base(&texts(refused), &model, &types),
                None,
                "refused: {refused}"
            );
        }
    }

    #[test]
    fn a_comparison_does_not_bind_the_base() {
        // `!=`, `==`, `<=` and `>=` are reads, not writes: the common
        // null-guard shape must stay admissible.
        for body in ["if ( s != 0 ) { }", "if ( s == 0 ) { }"] {
            assert!(
                admits(R, "struct r * s", body, "s -> a = 1"),
                "a comparison in `{body}` must not bind the base"
            );
        }
    }

    /// Card **CONSTRUCTOR-RESIDUALS**: the scalar-pointer return class admits a
    /// single `*` over a specifier list resolving to `Scalar`, and nothing else.
    /// Every neighbouring spelling is asserted refused in the same unit, so the
    /// class cannot widen by accident.
    #[test]
    fn only_a_single_star_scalar_return_is_a_scalar_pointer_result() {
        let model = model(
            "typedef int alias ; typedef int ( * fnptr ) ( void ) ; \
             struct q { int f ; } ; \
             int * plain ( void ) ; alias * through ( void ) ; \
             int * * deep ( void ) ; struct q * rec ( void ) ; void * opaque ( void ) ; \
             volatile int * hot ( void ) ; int flat ( void ) ; \
             fnptr * unresolved ( void ) ; enum e * tag ( void ) ;",
        );
        for admitted in ["plain", "through", "tag"] {
            assert!(model.scalar_pointer_result(admitted), "{admitted}");
        }
        for refused in [
            "deep",
            "rec",
            "opaque",
            "hot",
            "flat",
            "unresolved",
            "absent",
        ] {
            assert!(!model.scalar_pointer_result(refused), "{refused}");
        }
    }

    /// A second, disagreeing declaration retires the fact rather than competing
    /// with it. Two disagreeing declarations are not writable in valid C, so
    /// this direction is pinned here rather than in the Clang-backed family.
    #[test]
    fn a_disagreeing_second_declaration_retires_the_scalar_pointer_result() {
        assert!(model("int * f ( void ) ;").scalar_pointer_result("f"));
        assert!(!model("int * f ( void ) ; struct q * f ( void ) ;").scalar_pointer_result("f"));
        assert!(!model("struct q * f ( void ) ; int * f ( void ) ;").scalar_pointer_result("f"));
    }

    /// The reader's precision guard: an expression carrying the declarator
    /// shape is not a declaration, so it neither records nor retires a fact.
    #[test]
    fn an_expression_with_the_declarator_shape_does_not_retire_the_fact() {
        for expression in [
            "int * f ( void ) ; int g ( void ) { return * f ( ) ; }",
            "int * f ( void ) ; int a ; int g ( void ) { int x ; x = a * f ( ) ; return x ; }",
        ] {
            assert!(model(expression).scalar_pointer_result("f"), "{expression}");
        }
    }

    /// Attribute suffixes stand between the parameter list and the `;` in
    /// glibc's own declaration of `__errno_location`, after preprocessing.
    #[test]
    fn an_attribute_suffix_does_not_hide_the_declaration() {
        let model = model(
            "extern int * __errno_location ( void ) \
             __attribute__ ( ( __nothrow__ , __leaf__ ) ) __attribute__ ( ( __const__ ) ) ;",
        );
        assert!(model.scalar_pointer_result("__errno_location"));
    }

    #[test]
    fn an_arrow_on_a_record_value_and_a_dot_on_a_pointer_are_refused() {
        assert!(!admits(R, "int n", "struct r v ;", "v -> a = n"));
        assert!(!admits(R, "struct r * s , int n", "", "s . a = n"));
    }

    #[test]
    fn w44_chain_typedef_root_classifies_record_typedefs_and_fails_closed() {
        let m = model(
            "struct sub { int n ; } ; \
             typedef struct item item_t ; \
             struct item { struct sub * sub ; int k ; } ; \
             typedef struct def_item { struct sub * sub ; } def_item_t ; \
             typedef struct both_item both_t ; \
             typedef struct both_item { struct sub * sub ; } both_t ; \
             typedef def_item_t alias_t ; \
             typedef const def_item_t const_alias_t ; \
             typedef volatile def_item_t vol_alias_t ; \
             typedef union u_rec u_fwd_t ; \
             typedef union u_def { int x ; } u_def_t ; \
             typedef struct { int x ; } anon_t ; \
             typedef struct inc inc_t ; \
             typedef struct amb { int x ; } amb_t ; \
             struct amb { int y ; } ; \
             typedef struct a_s disagree_t ; \
             typedef struct b_s { int x ; } disagree_t ; \
             typedef cyc_b cyc_a ; \
             typedef cyc_a cyc_b ; \
             typedef struct item * ptr_t ;",
        );

        // Positive: forward, defining, forward+defining, chained, and `const`
        // typedefs of a tagged struct classify to `RecordPointer(tag)`.
        assert_eq!(
            m.declared_type(&["item_t"], 1, false),
            DeclaredType::RecordPointer("item".into())
        );
        assert_eq!(
            m.declared_type(&["const", "item_t"], 1, false),
            DeclaredType::RecordPointer("item".into())
        );
        assert_eq!(
            m.declared_type(&["def_item_t"], 1, false),
            DeclaredType::RecordPointer("def_item".into())
        );
        assert_eq!(
            m.declared_type(&["const", "def_item_t"], 1, false),
            DeclaredType::RecordPointer("def_item".into())
        );
        assert_eq!(
            m.declared_type(&["both_t"], 1, false),
            DeclaredType::RecordPointer("both_item".into())
        );
        assert_eq!(
            m.declared_type(&["alias_t"], 1, false),
            DeclaredType::RecordPointer("def_item".into())
        );
        assert_eq!(
            m.declared_type(&["const_alias_t"], 1, false),
            DeclaredType::RecordPointer("def_item".into())
        );

        // Card W45-MEMBER-RELEASE-UNTYPED-DECLARATIONS: anonymous defining
        // struct typedefs resolve to their synthetic `@anon:<name>` record key.
        assert_eq!(
            m.declared_type(&["anon_t"], 1, false),
            DeclaredType::RecordPointer("@anon:anon_t".into())
        );

        // Fail-closed: union, volatile, disagreeing, cyclic, unknown, and
        // starred pointer typedefs (`ptr_t *`) stay `Opaque`.
        for refused in [
            "u_fwd_t",
            "u_def_t",
            "vol_alias_t",
            "disagree_t",
            "cyc_a",
            "unknown_t",
            "ptr_t",
        ] {
            assert_eq!(
                m.declared_type(&[refused], 1, false),
                DeclaredType::Opaque,
                "expected Opaque for `{refused} *`"
            );
        }
        assert_eq!(
            m.declared_type(&["volatile", "def_item_t"], 1, false),
            DeclaredType::Opaque
        );
        // Incomplete and ambiguous struct tags never have a complete definition.
        assert!(!m.record_definition_is_complete("inc"));
        assert!(!m.record_definition_is_complete("amb"));

        // Verify `indirect_chain_access::parse_chain` directly on typedef roots.
        let chain_tokens = texts("p - > sub - > n");
        for (params, expected_ok) in [
            ("item_t * p", true),
            ("const item_t * p", true),
            ("def_item_t * p", true),
            ("const def_item_t * p", true),
            ("both_t * p", true),
            ("alias_t * p", true),
            ("const_alias_t * p", true),
            ("u_fwd_t * p", false),
            ("u_def_t * p", false),
            ("anon_t * p", false),
            ("inc_t * p", false),
            ("amb_t * p", false),
            ("vol_alias_t * p", false),
            ("volatile def_item_t * p", false),
            ("disagree_t * p", false),
            ("cyc_a * p", false),
            ("unknown_t * p", false),
        ] {
            let fn_types = types(&m, params, "");
            let parsed = crate::indirect_chain_access::parse_chain(&chain_tokens, 0, &m, &fn_types);
            assert_eq!(
                parsed.is_ok(),
                expected_ok,
                "unexpected parse_chain result for `{params}`: {parsed:?}"
            );
        }
    }

    #[test]
    fn w44_chain_typedef_root_end_to_end_verdicts() {
        if crate::clang_command().is_err() {
            return;
        }
        let contracts = qcore_schemas::contract::ResourceContracts::default();
        let analyze_status = |source: &str| -> &'static str {
            let result = crate::legacy_c::analyze_unrestricted_c11(
                &crate::legacy_c::C11TranslationUnit {
                    source,
                    ..Default::default()
                },
                "f",
                &contracts,
            )
            .unwrap_or_else(|err| panic!("fixture rejected by Clang: {err:?}\n{source}"));
            match result {
                crate::legacy_c::UnrestrictedLegacyResult::Safe(cert) => {
                    crate::legacy_c::check_legacy_safety_certificate(&cert)
                        .expect("Safe certificate must recheck");
                    "Safe"
                }
                crate::legacy_c::UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
                crate::legacy_c::UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
            }
        };

        // 1. Forward `typedef struct item item_t;` -> Safe (matches `struct item *p`).
        let forward_src = "\
            struct sub { int n; };\n\
            typedef struct item item_t;\n\
            struct item { struct sub *sub; };\n\
            int f(item_t *p) { return p->sub->n; }\n";
        assert_eq!(analyze_status(forward_src), "Safe");

        // 2. Defining `typedef struct item { ... } item_t;` -> Safe.
        let defining_src = "\
            struct sub { int n; };\n\
            typedef struct item { struct sub *sub; } item_t;\n\
            int f(item_t *p) { return p->sub->n; }\n";
        assert_eq!(analyze_status(defining_src), "Safe");

        // 3. Forward + defining `typedef struct item item_t; typedef struct item { ... } item_t;` -> Safe.
        let forward_and_defining_src = "\
            struct sub { int n; };\n\
            typedef struct item item_t;\n\
            typedef struct item { struct sub *sub; } item_t;\n\
            int f(item_t *p) { return p->sub->n; }\n";
        assert_eq!(analyze_status(forward_and_defining_src), "Safe");

        // 4. `const item_t *p` -> Safe.
        let const_src = "\
            struct sub { int n; };\n\
            typedef struct item { struct sub *sub; } item_t;\n\
            int f(const item_t *p) { return p->sub->n; }\n";
        assert_eq!(analyze_status(const_src), "Safe");

        // 5. Chained typedef `typedef item_t alias_t;` -> Safe.
        let chained_src = "\
            struct sub { int n; };\n\
            typedef struct item { struct sub *sub; } item_t;\n\
            typedef item_t alias_t;\n\
            int f(alias_t *p) { return p->sub->n; }\n";
        assert_eq!(analyze_status(chained_src), "Safe");

        // 6. Negative control: volatile typedef -> Unknown (fail-closed).
        let volatile_src = "\
            struct sub { int n; };\n\
            typedef struct item { struct sub *sub; } item_t;\n\
            void f(volatile item_t *p) { p->sub->n = 1; }\n";
        assert_eq!(analyze_status(volatile_src), "Unknown");

        // 7. Negative control: pointer-valued store through union typedef -> Unknown (fail-closed).
        let union_store_src = "\
            struct sub { int n; };\n\
            typedef union u_item { struct sub *sub; int tag; } u_item_t;\n\
            void f(u_item_t *p, struct sub *s) { p->sub = s; }\n";
        assert_eq!(analyze_status(union_store_src), "Unknown");
    }

    #[test]
    fn w43_return_access_operands_pointer_qualifiers() {
        let m = model(
            "\
            struct item { const struct item * const next; int x; }; \
            typedef struct item item_t;",
        );

        // Positive: top-level `const`, `restrict`, `__restrict`, `__restrict__`
        // after `*` resolve to `RecordPointer("item")`.
        for params in [
            "const struct item * const p",
            "struct item * const p",
            "struct item * restrict p",
            "struct item * __restrict p",
            "struct item * __restrict__ p",
            "const struct item * const restrict p",
            "const item_t * const p",
            "item_t * const p",
        ] {
            let fn_types = types(&m, params, "");
            assert_eq!(
                fn_types.declared("p"),
                Some(&DeclaredType::RecordPointer("item".into())),
                "expected RecordPointer(\"item\") for `{params}`"
            );
        }

        // Local declaration with top-level pointer qualifier and multi-declarator.
        let local_types = types(
            &m,
            "const struct item * const p",
            "const struct item * const a = p, * const b = p;",
        );
        assert_eq!(
            local_types.declared("a"),
            Some(&DeclaredType::RecordPointer("item".into()))
        );
        assert_eq!(
            local_types.declared("b"),
            Some(&DeclaredType::RecordPointer("item".into()))
        );

        // Struct member `const struct item * const next;` is continuable.
        assert_eq!(m.record_pointer_field("item", "next"), Some("item"));

        // Negative controls: `volatile` and `_Atomic` after `*` (or on pointee)
        // stay `Opaque` fail-closed.
        for params in [
            "struct item * volatile p",
            "struct item * _Atomic p",
            "const struct item * const volatile p",
            "const struct item * volatile const p",
            "struct item * const _Atomic p",
            "volatile struct item * const p",
            "_Atomic struct item * const p",
        ] {
            let fn_types = types(&m, params, "");
            assert_eq!(
                fn_types.declared("p"),
                Some(&DeclaredType::Opaque),
                "expected Opaque for `{params}`"
            );
        }

        // Post-comma declarator with `volatile` after `*` refuses fail-closed.
        let refused_multi = types(
            &m,
            "struct item *p",
            "struct item *a = p, * volatile b = p;",
        );
        assert!(!refused_multi.is_readable());
    }

    #[test]
    fn sub_object_store_member_class_isolates_unreadable_siblings_and_reads_enum_typedefs() {
        let m = model(
            "typedef enum { K_A , K_B } my_enum_t ; \
             typedef enum tagged_e { T_A , T_B } tagged_enum_t ; \
             typedef my_enum_t alias_enum_t ; \
             typedef enum { D_A } disagree_enum_t ; typedef int disagree_enum_t ; \
             typedef union { int ux ; void * up ; } u_td_t ; \
             struct rd_buf { \
                 int err ; \
                 char * name ; \
                 void * opaque ; \
                 my_enum_t kind ; \
                 tagged_enum_t tkind ; \
                 alias_enum_t akind ; \
                 enum tagged_e direct_enum ; \
                 disagree_enum_t bad_enum ; \
                 void ( * cb ) ( int ) ; \
                 int ( * cbs [ 2 ] ) ( void ) ; \
                 unsigned flags : 3 ; \
                 union { int u_err ; void * u_ptr ; } ; \
                 union { int n_err ; void * n_ptr ; } u_named ; \
                 u_td_t u_td ; \
                 volatile int vol ; \
                 _Atomic int atom ; \
                 char * * deep ; \
                 int arr [ 4 ] ; \
             } ; \
             union u_rec { int err ; char * name ; } ; \
             struct dup { int err ; } ; struct dup { int err ; } ;",
        );
        // Cleanly typed scalar, enum-typedef, and single-pointer siblings resolve.
        for scalar in ["err", "kind", "tkind", "akind", "direct_enum"] {
            assert_eq!(
                m.sub_object_store_member_class("rd_buf", scalar),
                SubObjectMemberClass::Scalar,
                "{scalar}"
            );
        }
        for ptr in ["name", "opaque"] {
            assert_eq!(
                m.sub_object_store_member_class("rd_buf", ptr),
                SubObjectMemberClass::Pointer,
                "{ptr}"
            );
        }
        // Unreadable siblings and hazardous members stay Unreadable.
        for bad in [
            "bad_enum", "cb", "cbs", "flags", "u_err", "u_ptr", "u_named", "u_td", "vol", "atom",
            "deep", "arr", "missing",
        ] {
            assert_eq!(
                m.sub_object_store_member_class("rd_buf", bad),
                SubObjectMemberClass::Unreadable,
                "{bad}"
            );
        }
        // Shared record_definition_is_complete remains false (zero regression).
        assert!(!m.record_definition_is_complete("rd_buf"));
        assert!(!m.scalar_field("rd_buf", "err"));
        // Unions and ambiguous structs refuse every member.
        assert_eq!(
            m.sub_object_store_member_class("u_rec", "err"),
            SubObjectMemberClass::Unreadable
        );
        assert_eq!(
            m.sub_object_store_member_class("u_rec", "name"),
            SubObjectMemberClass::Unreadable
        );
        assert_eq!(
            m.sub_object_store_member_class("dup", "err"),
            SubObjectMemberClass::Unreadable
        );
    }
}
