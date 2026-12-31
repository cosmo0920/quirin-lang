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

//! Resource-contract data model shared by the legacy-C analyzer, the
//! contract loader, and (future) providers.
//!
//! Moved verbatim from `qcore-compiler`'s `legacy_c` module (W0 of
//! `docs/GENERALIZATION_PLAN.md`). Types only: the analyzer and the
//! source-assumption recheck stay in the compiler crate.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::contract_lookup_record::{LookupRecorder, RecorderSlot};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceApiKind {
    Acquire,
    Release,
    Escape,
    /// A trusted resource-neutral call. Internal definitions never establish
    /// this contract automatically; a neutral summary for an internal function
    /// has to be inferred and validated like any other (see [`ContractTrust`]).
    Neutral,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceParameterMode {
    /// The call observes the argument without requiring resource custody.
    Borrowed,
    /// The caller must retain a known live resource across the call.
    Owned { nullable: bool },
    /// Custody moves to the callee, without claiming that the callee destroys it.
    Consumed { nullable: bool },
    /// The trusted call destroys the resource.
    Released { nullable: bool },
    /// Card U2 (§C04.25): origin-dispatched destructor.
    ///
    /// Discharges heap custody identically to [`Self::Released`] when the
    /// actual argument is a tracked heap-owned handle (or known null when
    /// `nullable`), treats structurally non-heap addresses (`&local` or
    /// `&parent->embedded_field`) as in-place teardown (`Borrowed`), and
    /// refuses fail-closed (`Unknown`) for any unproved or merged origin.
    ReleasedIfHeap { nullable: bool },
    /// The call initializes the pointed-to destination with fresh custody.
    Out { nullable: bool },
    /// The callee stores this resource under the resource passed at
    /// `owner_parameter`. Destruction or transfer of the owner cascades to it.
    Stored {
        owner_parameter: usize,
        nullable: bool,
    },
    /// The callee removes this resource from the aggregate passed at
    /// `owner_parameter`, restoring direct custody to the caller.
    Removed {
        owner_parameter: usize,
        nullable: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceReturnMode {
    #[default]
    None,
    Owned {
        nullable: bool,
    },
    /// The exact item restored from its checked owner is returned. This is
    /// the same identity, never a fresh allocation or an interior borrow.
    /// Requires a matching `Removed` parameter and a non-null owned parent.
    Removed {
        parameter: usize,
        nullable: bool,
    },
    /// On success the result replaces `parameter`; on failure the old resource
    /// remains live. A nullable result therefore requires path refinement
    /// before the replacement can be treated as complete.
    Reallocated {
        parameter: usize,
        nullable: bool,
    },
    /// Card W43-LIBC-RESULT-ALIAS: the result is **derived from** the pointer
    /// passed at `parameter` and owns nothing.
    ///
    /// It never acquires, discharges or transfers custody of the base.
    /// Releasing the result is not a release of the base, and releasing the
    /// base invalidates the result. `nullable` states whether the call may
    /// return NULL in place of a derived pointer; `const_dropped` records that
    /// the base parameter is declared `ptr<const, u8>` while the result is
    /// `ptr<mut, u8>` (`strchr`'s `const char *` in, `char *` out). The loader
    /// admits this mode only on a `Borrowed` pointer parameter and a pointer
    /// result, both of depth one.
    Derived {
        parameter: usize,
        extent: DerivedExtent,
        nullable: bool,
        const_dropped: bool,
    },
    /// Card U3 (§C04.24): `resource_return_arena_or_owned(arena, nullable|nonnull)`.
    ///
    /// Models constructors such as CFL's `*_in(struct cfl_arena *arena, ...)`
    /// that return a fresh heap-owned allocation when `arena == NULL` and an
    /// arena-carved region-borrowed handle when `arena != NULL`:
    /// - actual at `arena_param` proven `NULL` -> behaves identically to
    ///   `ResourceReturnMode::Owned { nullable }` (mints a heap obligation);
    /// - actual at `arena_param` proven non-null -> behaves identically to
    ///   `ResourceReturnMode::Derived { parameter: arena_param, extent: DerivedExtent::Borrowed, nullable, const_dropped: false }`
    ///   (no caller `free` obligation; invalidated when `arena` is released;
    ///   freeing it directly is `Unsafe`);
    /// - actual at `arena_param` has undecided nullness -> refuses fail-closed
    ///   as `Unknown` (`arena-nullness-undecided`).
    ArenaOrOwned {
        arena_param: usize,
        nullable: bool,
    },
}

/// Which part of the base object a [`ResourceReturnMode::Derived`] result may
/// designate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DerivedExtent {
    /// The result is the base pointer's own value (`memcpy` returns `dst`).
    Exact,
    /// The result points somewhere into the base object (`strchr`, `memchr`).
    Interior,
    /// Card **SLOT-MOVE-AND-INTERIOR-BORROW** (contract spec §C04.3.4, gateway
    /// rule 12y; USER DECISION 2026-10-05, `W48-CALLEE-DECISION-TABLE` class
    /// 8): the result is **borrowed from the parent** the base designates — an
    /// interior pointer, a child object the parent owns, or a child the call
    /// creates and links into the parent. It owns nothing; it is valid only
    /// while the parent lives and is not mutated through another path, so a
    /// consumer ends it at a parent release or at any call that may mutate the
    /// parent, and refuses every later use; a release of it is refused, never
    /// accused; a write through it is a write to the parent.
    Borrowed,
}

/// Card W43-DESCRIPTOR-RESOURCE-TRACKING: **which** obligation a custody
/// position creates or touches.
///
/// Before this card every tracked resource had one kind, so `free(fopen(…))`
/// and `fclose(malloc(…))` would both have discharged. A release now discharges
/// only an obligation of its own kind; a release of another kind is a
/// violation *candidate* and discharges nothing.
///
/// [`ResourceKind::Heap`] is the default, and it is what every declaration that
/// names no kind means, so every contract written before this card keeps its
/// meaning exactly. It is also the kind of every allocation-family wrapper the
/// corpus already declares: those declarations mix allocators (`free`,
/// `cfl_sds_destroy`, `flb_free`) inside one heap kind, as they did before.
///
/// [`ResourceKind::Descriptor`] is the one kind carried by an **integer** (a C
/// `int` file descriptor, whose failure value is `-1`, not NULL); every other
/// kind is carried by a pointer. See [`ResourceKind::is_integer`].
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// An allocation from the C heap or an allocator wrapper over it.
    #[default]
    Heap,
    /// A POSIX file descriptor (`open`, `socket`, `accept4`; `close`).
    Descriptor,
    /// A `FILE *` stream (`fopen`; `fclose`).
    Stream,
    /// A `DIR *` directory stream (`opendir`; `closedir`).
    Directory,
    /// Card **CG25-RESOURCE-KINDS**: a dynamic-library handle (`dlopen`;
    /// `dlclose`). Pointer-carried, failure value NULL. Not a heap pointer:
    /// `free` does not unload a library and `dlclose` does not free memory.
    DynamicLibrary,
    /// Card **CG25-RESOURCE-KINDS**: a compiled POSIX regular expression
    /// (`regcomp`; `regfree`). **In place**: the obligation lives in the
    /// caller's `regex_t` storage, which the call initialises, not in a
    /// returned pointer. Its failure value is a nonzero status from the
    /// initialising call. See [`ResourceKind::is_in_place`].
    Regex,
    /// Card **REFCOUNT-RESOURCE-KIND** (§C04.17, gateway rule 13b) and Card U4
    /// (§C04.17.2): one reference a function holds on a reference-counted
    /// object. Pointer-carried. Created by `resource_reference_kept`,
    /// `resource_reference_acquired`, or `resource_return_kind(reference)` and
    /// discharged only by `resource_reference_dropped`, never by a heap
    /// release; no `resource_kind` clause spells it, because its obligation is
    /// counted per object rather than owned per pointer.
    Reference,
    /// Card **CURRENT-CONTEXT-NEW-TRIAGE** (D3, gateway rule 11v): a POSIX
    /// thread-specific data key (`pthread_key_create`; `pthread_key_delete`).
    /// **In place**: `pthread_key_create` initialises the caller's
    /// `pthread_key_t` and returns a status. Unlike [`ResourceKind::Regex`]
    /// its finaliser takes the key **by value**
    /// ([`ResourceKind::finalised_by_value`]).
    ThreadKey,
    /// Card **ADDRINFO-RESOURCE-KIND**: a POSIX `struct addrinfo` list
    /// (`getaddrinfo`; `freeaddrinfo`). Pointer-carried, delivered through an
    /// out-slot on zero return. Not a generic heap allocation: `free` does not
    /// release an `addrinfo` list and `freeaddrinfo` does not free heap memory.
    AddrInfo,
    /// Card **ONIGMO-RELEASER-KIND**: a compiled Onigmo regular expression
    /// (`onig_new`; `onig_free`). Pointer-carried, delivered through an
    /// out-slot. Not a generic heap allocation: `free` leaks its interior
    /// (`onig_free_body`), and `onig_free` does not release heap or region
    /// objects.
    OnigmoRegex,
    /// Card **ONIGMO-RELEASER-KIND**: an Onigmo match region
    /// (`onig_region_new`; `onig_region_free(r, 1)`). Pointer-carried, failure
    /// value NULL. Not a generic heap allocation and distinct from
    /// [`ResourceKind::OnigmoRegex`]: `free` leaks its `beg`/`end` arrays and
    /// `onig_free` does not release a region.
    OnigmoRegion,
}

/// Card **CG25-RESOURCE-KINDS**: what carries a kind's identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceCarrier {
    /// A pointer value; the failure value is NULL.
    Pointer,
    /// An `int`; the failure value is the sentinel `-1`.
    Integer,
    /// Caller storage the call initialises in place; the failure value is a
    /// nonzero status returned by the initialising call.
    Storage,
}

impl ResourceKind {
    /// Every kind, in declaration order.
    pub const ALL: [Self; 11] = [
        Self::Heap,
        Self::Descriptor,
        Self::Stream,
        Self::Directory,
        Self::DynamicLibrary,
        Self::Regex,
        Self::Reference,
        Self::ThreadKey,
        Self::AddrInfo,
        Self::OnigmoRegex,
        Self::OnigmoRegion,
    ];

    #[must_use]
    pub const fn is_heap(&self) -> bool {
        matches!(self, Self::Heap)
    }

    /// Card **CG25-RESOURCE-KINDS**: what carries this kind's identity.
    #[must_use]
    pub const fn carrier(self) -> ResourceCarrier {
        match self {
            Self::Descriptor => ResourceCarrier::Integer,
            Self::Regex | Self::ThreadKey => ResourceCarrier::Storage,
            Self::Heap
            | Self::Stream
            | Self::Directory
            | Self::DynamicLibrary
            | Self::Reference
            | Self::AddrInfo
            | Self::OnigmoRegex
            | Self::OnigmoRegion => ResourceCarrier::Pointer,
        }
    }

    /// Card **CG25-RESOURCE-KINDS**: whether this kind is initialised into
    /// caller storage. Its obligation is bound to the storage a `&NAME`
    /// actual designates, its initialisation can fail only by a nonzero
    /// status, and the storage is custody, never data, while it is tracked.
    #[must_use]
    pub const fn is_in_place(self) -> bool {
        matches!(self.carrier(), ResourceCarrier::Storage)
    }

    /// Card **CURRENT-CONTEXT-NEW-TRIAGE** (D3): whether this in-place kind's
    /// finaliser and uses take the object **by value** (a `pthread_key_t`
    /// passed as itself) rather than by its address. Its initialiser still
    /// takes the address.
    #[must_use]
    pub const fn finalised_by_value(self) -> bool {
        matches!(self, Self::ThreadKey)
    }

    /// Whether this kind's identity is carried by an integer rather than a
    /// pointer. Its failure value is then a **sentinel** (`-1`), not NULL, so a
    /// contract states its validity with `sentinel`/`valid` rather than
    /// `nullable`/`nonnull`, and a null test of it (`if (fd)`) refines nothing.
    #[must_use]
    pub const fn is_integer(self) -> bool {
        matches!(self.carrier(), ResourceCarrier::Integer)
    }

    /// The contract-module spelling. `heap` is never written: it is spelled by
    /// the absence of a kind clause.
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Heap => "heap",
            Self::Descriptor => "descriptor",
            Self::Stream => "stream",
            Self::Directory => "directory",
            Self::DynamicLibrary => "dynamic_library",
            Self::Regex => "regex",
            Self::Reference => "reference",
            Self::ThreadKey => "thread_key",
            Self::AddrInfo => "addrinfo",
            Self::OnigmoRegex => "onigmo_regex",
            Self::OnigmoRegion => "onigmo_region",
        }
    }

    /// The kind a contract-module spelling names, if any.
    #[must_use]
    pub fn from_spelling(spelling: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.spelling() == spelling)
    }
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ResourceFunctionContract {
    pub parameters: Vec<ResourceParameterMode>,
    pub result: ResourceReturnMode,
    /// Card W43-DESCRIPTOR-RESOURCE-TRACKING: the **non-heap** kind of each
    /// custody-bearing parameter, by index. A parameter absent here is heap.
    /// Omitted from the serialized form when empty, so every contract without
    /// a kind serializes byte for byte as it did before the card. Never holds
    /// [`ResourceKind::Heap`]: [`Self::with_parameter_kind`] normalizes it away,
    /// so two contracts that mean the same thing compare equal.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameter_kinds: BTreeMap<usize, ResourceKind>,
    /// Card W43-DESCRIPTOR-RESOURCE-TRACKING: the kind of an owned or
    /// reallocated result. Heap by default, and omitted when heap.
    #[serde(default, skip_serializing_if = "ResourceKind::is_heap")]
    pub result_kind: ResourceKind,
    /// Card W45-FB-RETRY-LIFETIME: what the call does to an intrusive
    /// container's membership of the object a `resource_borrowed` parameter
    /// designates (contract specification §C04.8). Omitted when empty, so every
    /// contract without one serializes byte for byte as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub container_effects: BTreeMap<usize, ContainerEffect>,
    /// Card W45-FB-RETRY-LIFETIME: the counted-user clauses (contract
    /// specification §C04.7). Omitted when empty.
    #[serde(default, skip_serializing_if = "CountedUserClauses::is_empty")]
    pub counted_users: CountedUserClauses,
    /// Card **LERI-HELD-AND-LINK-MEMBER-PREMISES** (gateway rule 46): the link
    /// member an element destroyer's unlink removes, by the index of the
    /// parameter it unlinks and releases (`resource_unpublished(p, MEMBER)`,
    /// contract specification §C04.8): the call runs `mk_list_del(&p->MEMBER)`.
    /// Omitted when empty, so every contract without one serializes byte for
    /// byte as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub link_members: BTreeMap<usize, String>,
    /// Card **CG25-IN-PLACE-REGEX-REGERROR-FAILURE-EDGE** (contract
    /// specification §C04.6.1, gateway rule 74n): the in-place use positions
    /// whose use is defined on an object whose initialiser may have failed
    /// (`resource_kind_failure_use(p, KIND)`: `regerror`'s `preg`). Each is a
    /// by-address `resource_borrowed` position of an in-place kind. Omitted
    /// when empty, so every contract without one serializes byte for byte as
    /// before.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub failure_uses: BTreeSet<usize>,
    /// Card **LERI-HELD-FORMAL-LINK-OBLIGATION** (gateway rule 91 (5),
    /// contract specification §C04.8): the entry precondition
    /// `resource_links_valid(p, MEMBER)`, by the index of a bound position:
    /// `p`'s `MEMBER` links are valid at the call, and the caller owes it. It
    /// states nothing about the exit: the position's own mode (and any
    /// container effect elsewhere) is the exit effect, so an exit class that
    /// stores or keeps `p` states the obligation without an unlink. A consumer
    /// that does not check it MUST refuse the call
    /// ([`Self::has_container_effect`]). Omitted when empty, so every contract
    /// without one serializes byte for byte as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub link_preconditions: BTreeMap<usize, String>,
    /// Explicitly declared `resource_confined_writes(p)` positions (or same-unit
    /// inferred confined borrows): a `Borrowed` parameter whose writes are
    /// confined to the object/handle designated by `p` and never alias unrelated
    /// caller `Out` slots (`QCore.OutSlotCallWrite.Reach.confinedWrites`).
    /// Omitted when empty, so every contract without one serializes byte for
    /// byte as before.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub confined_writes: BTreeSet<usize>,
    /// Card **OUT-PARAM-UNCONDITIONAL-WRITERS** (contract specification
    /// §C04.2, `resource_written(p)`): the `resource_borrowed` pointer
    /// positions through which the callee stores a complete value of the
    /// pointee type on **every** normal return whenever the argument is
    /// non-null. The stored value is plain data: no custody moves, and every
    /// custody rule keeps reading the position as `Borrowed`. Only the source
    /// review's initialization check reads it. Omitted when empty, so every
    /// contract without one serializes byte for byte as before.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub written: BTreeSet<usize>,
    /// Frame-interior custody effects on caller-owned container parameters'
    /// interior pointer members (`QCore.FrameInteriorCustody`).
    /// Omitted when empty, so every contract without one serializes byte for
    /// byte as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interior_limited: Vec<InteriorLimitedEffect>,
    /// Weak interior-boundary alignment/stride multiple in bytes (`quant #align N multiple;`),
    /// effective only within interior/frame custody (e.g. 16 bytes for SSE2/NEON SIMD).
    /// Omitted when `None` so existing serialized contracts remain byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simd_align_bytes: Option<u32>,
    /// Card U5 (`MEMBER-EFFECT-STORES`, §C04.26, `QCore.MemberSlotOutParam`):
    /// `resource_member_out(p, field, nullable|nonnull)` clauses declaring
    /// that the callee stores a fresh owned allocation into `p->field`,
    /// transferring custody to `p` (discharged by `p`'s destructor, with no
    /// orphan local obligation). Omitted when empty so existing serialized
    /// contracts remain byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub member_slot_outs: Vec<MemberSlotOutEffect>,
    /// Card S3 (Rule 11rb, §C04.27, `QCore.FieldInvarianceAcrossCall`):
    /// `resource_field_unchanged(p, field.path)` clauses declaring that the
    /// callee does not modify the struct field at `field_path` reachable
    /// through pointer parameter `param_index`. Omitted when empty so
    /// existing serialized contracts remain byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub field_unchanged: Vec<FieldUnchangedEffect>,
    /// Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`):
    /// `resource_consumed_on_nonnull_result(p, nullable|nonnull)` clauses
    /// declaring that parameter `param_index` is consumed iff the pointer
    /// return value is non-null, and remains caller-owned when the return
    /// value is `NULL`. Omitted when empty so existing serialized contracts
    /// remain byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ptr_nullness_handoffs: Vec<PtrNullnessHandoffEffect>,
    /// Card V1 (§C04.29, `QCore.EventLoopConcurrency`):
    /// `resource_event_registered(evl, owner)` and
    /// `resource_event_unregistered(evl, owner)` clauses declaring that the
    /// callee registers or unregisters `owner`'s embedded event with event loop
    /// `evl`. Omitted when empty so existing serialized contracts remain
    /// byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub event_registrations: Vec<EventRegistrationEffect>,
    /// Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`):
    /// paired `resource_callback_member_invoked(holder, TAG.FIELD, ...)` and
    /// `resource_on_return(op, k, resource_out(out_param, nullable|nonnull))`
    /// clauses declaring that the callee invokes a callback member on
    /// `holder_param` and allocates an owned heap handle into `*out_param` iff
    /// the integer return code satisfies `return_relation`. Omitted when empty
    /// so existing serialized contracts remain byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub callback_return_outs: Vec<CallbackReturnOutEffect>,
    /// Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`):
    /// `resource_released_on_return(p, eq|ne|ge|gt|le|lt, val, nullable|nonnull)`
    /// clauses declaring that parameter `param_index` is released iff the
    /// integer return value satisfies `return_relation`, and remains
    /// caller-owned otherwise. Omitted when empty so existing serialized
    /// contracts remain byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditional_releases: Vec<ConditionalReleaseEffect>,
    /// Card U11 / Z1 (§C04.24.2 / §C04.32, `QCore.StructFieldArenaReturn`):
    /// `resource_return_arena_or_owned(base.field, nullable|nonnull)` clause
    /// declaring that the callee returns a fresh heap-owned allocation when
    /// `base->field` is proved `NULL`, an arena-borrowed handle tied to `base`
    /// when `base->field` is proved non-null, and refuses fail-closed when
    /// `base` or `base->field` nullness is undecided or mutated. Omitted when
    /// `None` so existing serialized contracts remain byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub struct_field_arena_return: Option<StructFieldArenaReturnEffect>,
    /// Card U13 / AA1 (§C04.15.2 / §C04.33, `QCore.MultiParentBorrow`):
    /// `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`
    /// clause declaring that the callee returns a non-owning pointer borrowed
    /// from one of the listed candidate parent parameters; live iff ALL
    /// candidate parents are live, invalidated as soon as ANY candidate parent
    /// is released or mutated, and direct release is `Unsafe`
    /// (`InvalidRelease`). Omitted when `None` so existing serialized contracts
    /// remain byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multi_parent_borrow: Option<MultiParentBorrowEffect>,
    /// Card **CUSTODY-BREAKAGE-ERRNO-WRITE-SET** (gateway rule 5h): what the
    /// callee is stated to store into `errno` (the scalar accessor's object).
    /// Absent (`None`) means unmodelled / unknown (fail-closed: CB-5 refusal).
    /// Omitted when `None` so existing serialized contracts remain
    /// byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errno_write_set: Option<ErrnoWriteSet>,
    /// Card **REALLOC-CO-ACTUAL-TOLERANT-CALLEES** (gateway rule 109):
    /// `resource_realloc_reads_before_free(p)` positions on a
    /// `resource_return_reallocated` declaration. Each listed `Borrowed`
    /// parameter is either read/tolerated by the callee before freeing the
    /// reallocated object (e.g., `cfl_sds_cat`'s `str`) or is a scalar value
    /// evaluated before the call (e.g., `flb_sds_increase`'s `len`), so rule
    /// 109 does not refuse a co-actual at that position naming the reallocated
    /// object. Omitted when empty so existing serialized contracts remain
    /// byte-identical.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub realloc_reads_before_free: BTreeSet<usize>,
    /// Card **W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL**: parameter indices `k`
    /// of an inferred same-unit `Owned { nullable: true }` summary for which
    /// every reachable exit path with parameter `k` definitely `NULL` returns
    /// definitely `NULL` without acquiring or escaping any resource. At a
    /// caller whose actual argument `k` is definitely `NULL`, the call binds
    /// the destination as definitely `NULL` without creating a fresh owned
    /// allocation. Omitted when empty so existing serialized contracts remain
    /// byte-identical.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub null_when_param_null: BTreeSet<usize>,
}

/// Card **CUSTODY-BREAKAGE-ERRNO-WRITE-SET** (gateway rule 5h): what a
/// declared callee is stated to store into `errno`.
///
/// Absence (`Option::None` on [`ResourceFunctionContract::errno_write_set`])
/// is fail-closed: the callee is neither proven to preserve `errno` (so a
/// disagreeing-observation leak cannot be dismissed to `Safe`) nor documented
/// to store any particular value (so it cannot validate a leak to `Unsafe`;
/// CB-5's `Unknown` refusal stands).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrnoWriteSet {
    /// `ensures normal resource_errno_no_store();` — the callee never stores
    /// into `errno` on any normal return.
    NoStore,
    /// `ensures normal resource_errno_no_store_on_success();` — on its success
    /// arm (returning a live acquired resource), the callee stores nothing into
    /// `errno`. Only discharges the acquiring node of the leaked site itself;
    /// at any other call site it is treated fail-closed as unproven.
    NoStoreOnSuccess,
    /// `ensures normal resource_errno_may_store(K1, K2, ...);` — the callee
    /// may store only the listed non-negative decimal integer values into
    /// `errno` (e.g., `34` for `ERANGE`). Values in the set witness that the
    /// callee can store `K` (deciding a genuine leak as `Unsafe`); values
    /// outside the set are proven not to be stored by this callee.
    MayStore(BTreeSet<String>),
}

/// Card U13 / AA1 (§C04.15.2 / §C04.33, `QCore.MultiParentBorrow`):
/// `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)` effect on
/// a `ResourceFunctionContract`, binding the returned non-owning view's
/// lifetime to the conjunction of all listed candidate parent parameters.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MultiParentBorrowEffect {
    pub parent_params: Vec<usize>,
    pub nullable: bool,
}

/// Card U11 / Z1 (§C04.24.2 / §C04.32, `QCore.StructFieldArenaReturn`):
/// `resource_return_arena_or_owned(base.field, nullable|nonnull)` effect on a
/// `ResourceFunctionContract`, dispatching return custody on the nullness of
/// `base_param->field_name`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StructFieldArenaReturnEffect {
    pub base_param: usize,
    pub field_name: String,
    pub nullable: bool,
}

/// Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`):
/// `resource_released_on_return(p, eq|ne|ge|gt|le|lt, val, nullable|nonnull)`
/// effect on a `ResourceFunctionContract`, declaring that parameter
/// `param_index` is released iff the integer return value satisfies
/// `return_relation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ConditionalReleaseEffect {
    pub param_index: usize,
    pub return_relation: crate::relational_post::ReturnRelation,
    pub nullable: bool,
}

/// Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`):
/// paired `resource_callback_member_invoked(holder, TAG.FIELD, ...)` and
/// `resource_on_return(op, k, resource_out(out_param, nullable|nonnull))`
/// effect on a `ResourceFunctionContract`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CallbackReturnOutEffect {
    pub holder_param: usize,
    pub struct_tag: String,
    pub field_name: String,
    pub return_relation: crate::relational_post::ReturnRelation,
    pub out_param: usize,
    pub nullable: bool,
}

/// Card V1 (§C04.29, `QCore.EventLoopConcurrency`): event-loop registration
/// custody operation declared by `resource_event_registered(evl, owner)` or
/// `resource_event_unregistered(evl, owner)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EventRegistrationOp {
    Register,
    Unregister,
}

/// Card V1 (§C04.29, `QCore.EventLoopConcurrency`):
/// `resource_event_registered(evl, owner)` /
/// `resource_event_unregistered(evl, owner)` — the callee registers or
/// unregisters `owner_param`'s embedded event with event loop `loop_param`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EventRegistrationEffect {
    pub loop_param: usize,
    pub owner_param: usize,
    pub op: EventRegistrationOp,
}

/// Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`):
/// `resource_consumed_on_nonnull_result(p, nullable|nonnull)` — the callee
/// consumes parameter `param_index` iff its pointer return value is non-null,
/// and leaves `param_index` caller-owned when it returns `NULL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PtrNullnessHandoffEffect {
    pub param_index: usize,
    pub nullable: bool,
}

/// Card S3 (Rule 11rb, §C04.27, `QCore.FieldInvarianceAcrossCall`):
/// `resource_field_unchanged(p, field.path)` — the callee guarantees that
/// the struct field at `field_path` reachable through pointer parameter
/// `param_index` is not modified during the call.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FieldUnchangedEffect {
    pub param_index: usize,
    pub field_path: Vec<String>,
}

/// Card U5 (`MEMBER-EFFECT-STORES`, §C04.26, `QCore.MemberSlotOutParam`):
/// `resource_member_out(p, field, nullable|nonnull)` — the callee writes a
/// fresh owned resource into the struct member slot `p->field`, transferring
/// custody to `p`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MemberSlotOutEffect {
    pub parameter: usize,
    pub field: String,
    pub nullable: bool,
}

/// Frame-interior custody effect on a caller-owned container parameter's
/// interior pointer member (`QCore.FrameInteriorCustody`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteriorLimitedEffect {
    /// Container initializer: interior member starts NULL (`inactive`).
    Init { parameter: usize, member: String },
    /// Reallocating write into interior member (`inactive | live -> live`,
    /// `moved_out -> fault`).
    Owned { parameter: usize, member: String },
    /// Releases interior member (`inactive | live -> inactive`,
    /// `moved_out -> fault`).
    Released { parameter: usize, member: String },
}

impl InteriorLimitedEffect {
    #[must_use]
    pub const fn parameter(&self) -> usize {
        match self {
            Self::Init { parameter, .. }
            | Self::Owned { parameter, .. }
            | Self::Released { parameter, .. } => *parameter,
        }
    }

    #[must_use]
    pub fn member(&self) -> &str {
        match self {
            Self::Init { member, .. }
            | Self::Owned { member, .. }
            | Self::Released { member, .. } => member,
        }
    }
}

/// Card **W45-FB-RETRY-LIFETIME**: an intrusive-container effect on the object
/// an argument designates (contract specification §C04.8).
///
/// The parameter keeps its `resource_borrowed` custody mode for every rule that
/// reads modes (the ABI projection, the admission of a member address). The
/// effect is what moves custody: a consumer that does not apply it MUST refuse
/// the call rather than read it as a borrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "effect")]
pub enum ContainerEffect {
    /// `resource_published(entry, container)`: the object whose member (or
    /// which) `entry` designates is linked into the container reached through
    /// `container_parameter`, and the container holds it from then on.
    Published { container_parameter: usize },
    /// `resource_unpublished(entry)`: the object is unlinked from the container
    /// that holds it, and custody returns to the caller.
    Unpublished,
    /// Card **LIST-ENTRY-RELEASE-IDENTITY** (gateway rule 43): the call may
    /// unlink, and then release or hand on, objects linked in the container
    /// this parameter reaches; the container itself is borrowed and outlives
    /// the call. Only a derived summary states it (a body that took custody
    /// of an element of a container rooted at this formal); a consumer that
    /// does not apply it MUST refuse the call, and one that does forgets every
    /// object it had published, since the call may have released any of them.
    ElementsReleased,
}

/// Card **W45-FB-RETRY-LIFETIME**: one counted-user operation on the object a
/// `resource_borrowed` pointer parameter designates (§C04.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserEffect {
    /// `resource_user_added(p)`: one user is added; the caller owes its drop.
    Added,
    /// `resource_user_dropped(p)`: one user is dropped and no release check
    /// runs, so the object may be left unreferenced until one does.
    Dropped,
    /// `resource_user_dropped_checked(p)`: one user is dropped and the release
    /// check runs; the object may be destroyed.
    DroppedChecked,
    /// `resource_user_release_check(p)`: the release check alone; the object
    /// may be destroyed when it has no user left.
    ReleaseCheck,
}

/// Card **W45-FB-RETRY-LIFETIME**: one declared counter operation: its effect
/// and the member that holds the count (`resource_user_added(task, users)`
/// counts in `task->users`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UserOperation {
    pub effect: UserEffect,
    pub counter: String,
}

/// Entry-state guard on a `resource_user_exit` clause:
/// `when(MEMBER == VALUE)` — partitions counted-user exits across exact
/// discrete scalar/enum values of `MEMBER` without subtyping.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UserExitGuard {
    pub member: String,
    pub value: i64,
}

/// Card **W45-FB-RETRY-LIFETIME**: `resource_user_exit(p, RETURNED, DELTA[, when(M == V)])`.
///
/// On every normal return whose value is the integer `returned` (and whose
/// entry state satisfies `guard`, when present), the call has added `delta`
/// users (net: `-1`, `0` or `1`) to the object parameter `parameter`
/// designates. When `unchecked_drop` is true (`dropped_unchecked`), the drop
/// was performed without a release check and transfers the release-check
/// obligation to every caller taking that return branch. A body defined in the
/// analysed unit is checked against it; a caller applies it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UserExitClause {
    pub parameter: usize,
    pub returned: i64,
    pub delta: i8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unchecked_drop: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<UserExitGuard>,
}

/// Card **W45-FB-RETRY-LIFETIME**: every counted-user clause of one declaration.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CountedUserClauses {
    /// The operation performed on each parameter, by index.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub effects: BTreeMap<usize, UserOperation>,
    /// `resource_user_neutral()`: the call adds, drops and checks no user of
    /// any object.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub neutral: bool,
    /// The declared exit clauses, in declaration order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exits: Vec<UserExitClause>,
}

impl CountedUserClauses {
    /// Whether the declaration states nothing about counted users.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.effects.is_empty() && !self.neutral && self.exits.is_empty()
    }
}

/// Written by hand so that a contract with no kind prints exactly as the
/// derived implementation did before card W43-DESCRIPTOR-RESOURCE-TRACKING:
/// the corpus audit renders a `SummaryConflict` through this text, and a
/// vocabulary addition must not move a verdict-bearing byte.
impl std::fmt::Debug for ResourceFunctionContract {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut debug = f.debug_struct("ResourceFunctionContract");
        debug
            .field("parameters", &self.parameters)
            .field("result", &self.result);
        if !self.parameter_kinds.is_empty() {
            debug.field("parameter_kinds", &self.parameter_kinds);
        }
        if !self.result_kind.is_heap() {
            debug.field("result_kind", &self.result_kind);
        }
        if !self.container_effects.is_empty() {
            debug.field("container_effects", &self.container_effects);
        }
        if !self.counted_users.is_empty() {
            debug.field("counted_users", &self.counted_users);
        }
        if !self.link_members.is_empty() {
            debug.field("link_members", &self.link_members);
        }
        if !self.failure_uses.is_empty() {
            debug.field("failure_uses", &self.failure_uses);
        }
        if !self.link_preconditions.is_empty() {
            debug.field("link_preconditions", &self.link_preconditions);
        }
        if !self.confined_writes.is_empty() {
            debug.field("confined_writes", &self.confined_writes);
        }
        if !self.written.is_empty() {
            debug.field("written", &self.written);
        }
        if !self.interior_limited.is_empty() {
            debug.field("interior_limited", &self.interior_limited);
        }
        if !self.member_slot_outs.is_empty() {
            debug.field("member_slot_outs", &self.member_slot_outs);
        }
        if !self.field_unchanged.is_empty() {
            debug.field("field_unchanged", &self.field_unchanged);
        }
        if !self.ptr_nullness_handoffs.is_empty() {
            debug.field("ptr_nullness_handoffs", &self.ptr_nullness_handoffs);
        }
        if !self.event_registrations.is_empty() {
            debug.field("event_registrations", &self.event_registrations);
        }
        if !self.callback_return_outs.is_empty() {
            debug.field("callback_return_outs", &self.callback_return_outs);
        }
        if !self.conditional_releases.is_empty() {
            debug.field("conditional_releases", &self.conditional_releases);
        }
        if let Some(effect) = &self.struct_field_arena_return {
            debug.field("struct_field_arena_return", effect);
        }
        if let Some(effect) = &self.multi_parent_borrow {
            debug.field("multi_parent_borrow", effect);
        }
        if let Some(write_set) = &self.errno_write_set {
            debug.field("errno_write_set", write_set);
        }
        if !self.realloc_reads_before_free.is_empty() {
            debug.field("realloc_reads_before_free", &self.realloc_reads_before_free);
        }
        if !self.null_when_param_null.is_empty() {
            debug.field("null_when_param_null", &self.null_when_param_null);
        }
        debug.finish()
    }
}

impl ResourceFunctionContract {
    #[must_use]
    pub fn new(
        parameters: impl IntoIterator<Item = ResourceParameterMode>,
        result: ResourceReturnMode,
    ) -> Self {
        Self {
            parameters: parameters.into_iter().collect(),
            result,
            parameter_kinds: BTreeMap::new(),
            result_kind: ResourceKind::Heap,
            container_effects: BTreeMap::new(),
            counted_users: CountedUserClauses::default(),
            link_members: BTreeMap::new(),
            failure_uses: BTreeSet::new(),
            link_preconditions: BTreeMap::new(),
            confined_writes: BTreeSet::new(),
            written: BTreeSet::new(),
            interior_limited: Vec::new(),
            simd_align_bytes: None,
            member_slot_outs: Vec::new(),
            field_unchanged: Vec::new(),
            ptr_nullness_handoffs: Vec::new(),
            event_registrations: Vec::new(),
            callback_return_outs: Vec::new(),
            conditional_releases: Vec::new(),
            struct_field_arena_return: None,
            multi_parent_borrow: None,
            errno_write_set: None,
            realloc_reads_before_free: BTreeSet::new(),
            null_when_param_null: BTreeSet::new(),
        }
    }

    /// Card W45-FB-RETRY-LIFETIME: whether the call has an intrusive-container
    /// effect. Every route that admits a call as the identity on custody
    /// because its modes are all `Borrowed` MUST refuse such a call instead.
    #[must_use]
    pub fn has_container_effect(&self) -> bool {
        // Card LERI-HELD-FORMAL-LINK-OBLIGATION (gateway rule 91 (5)): an
        // entry link precondition is checked where container effects are, so
        // every route that does not apply them refuses it too.
        !self.container_effects.is_empty() || !self.link_preconditions.is_empty()
    }

    /// Card W45-FB-RETRY-LIFETIME: the same contract without its container
    /// (with their link members), counted-user and failure-use clauses — the part a derived custody summary can
    /// state, and so the part it is compared with.
    #[must_use]
    pub fn custody_projection(&self) -> Self {
        let mut projection = self.clone();
        projection.container_effects.clear();
        projection.counted_users = CountedUserClauses::default();
        projection.link_members.clear();
        // Card CG25-IN-PLACE-REGEX-REGERROR-FAILURE-EDGE: no derived summary
        // states where a use is defined on a failed object.
        projection.failure_uses.clear();
        // Card LERI-HELD-FORMAL-LINK-OBLIGATION: nor a link precondition.
        projection.link_preconditions.clear();
        projection.confined_writes.clear();
        // Card OUT-PARAM-UNCONDITIONAL-WRITERS: nor an unconditional plain
        // write; it states nothing about custody.
        projection.written.clear();
        // Card S3 (Rule 11rb, §C04.27): field-invariance clauses state a
        // frame non-mutation property, not custody.
        projection.field_unchanged.clear();
        // Card V1 (§C04.29): no derived summary states event-loop registration
        // custody.
        projection.event_registrations.clear();
        // Card U14 / X2 (§C04.19.5 / §C04.30): no derived summary states
        // callback-member + return-correlated out-parameter custody.
        projection.callback_return_outs.clear();
        // Card U15 / Y1 (§C04.25.2 / §C04.31): no derived summary states
        // return-correlated conditional release custody.
        projection.conditional_releases.clear();
        // Card U11 / Z1 (§C04.24.2 / §C04.32): no derived summary states
        // struct-field arena-conditional return custody.
        projection.struct_field_arena_return = None;
        // Card U13 / AA1 (§C04.15.2 / §C04.33): no derived summary states
        // multi-parent borrowed return custody.
        projection.multi_parent_borrow = None;
        // Card CUSTODY-BREAKAGE-ERRNO-WRITE-SET: no derived custody summary
        // states an errno write-set.
        projection.errno_write_set = None;
        // Card REALLOC-CO-ACTUAL-TOLERANT-CALLEES: no derived summary states
        // reallocation co-actual evaluation/read order.
        projection.realloc_reads_before_free.clear();
        // Card W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL: inferred argument-
        // conditional nullness refines an owned-nullable summary without
        // contradicting a declared contract that omits it.
        projection.null_when_param_null.clear();
        projection
    }

    /// The same contract with parameter `index` of kind `kind`.
    #[must_use]
    pub fn with_parameter_kind(mut self, index: usize, kind: ResourceKind) -> Self {
        if kind.is_heap() {
            self.parameter_kinds.remove(&index);
        } else {
            self.parameter_kinds.insert(index, kind);
        }
        self
    }

    /// The same contract with an owned or reallocated result of kind `kind`.
    #[must_use]
    pub const fn with_result_kind(mut self, kind: ResourceKind) -> Self {
        self.result_kind = kind;
        self
    }

    /// Card OUT-PARAM-UNCONDITIONAL-WRITERS: whether the call stores a
    /// complete value through parameter `index` on every normal return
    /// (`resource_written`).
    #[must_use]
    pub fn writes_on_every_return(&self, index: usize) -> bool {
        self.written.contains(&index)
    }

    /// Card CG25-IN-PLACE-REGEX-REGERROR-FAILURE-EDGE: whether the use at
    /// parameter `index` is declared defined on a possibly failed in-place
    /// object (`resource_kind_failure_use`).
    #[must_use]
    pub fn is_failure_use(&self, index: usize) -> bool {
        self.failure_uses.contains(&index)
    }

    /// Card REALLOC-CO-ACTUAL-TOLERANT-CALLEES: whether parameter `index` is
    /// declared read before the reallocated object is freed
    /// (`resource_realloc_reads_before_free`).
    #[must_use]
    pub fn realloc_tolerates_co_actual(&self, index: usize) -> bool {
        self.realloc_reads_before_free.contains(&index)
    }

    /// The kind of parameter `index`: heap unless declared otherwise.
    #[must_use]
    pub fn parameter_kind(&self, index: usize) -> ResourceKind {
        self.parameter_kinds
            .get(&index)
            .copied()
            .unwrap_or(ResourceKind::Heap)
    }

    /// Whether any position of this contract names a non-heap kind.
    #[must_use]
    pub fn has_non_heap_kind(&self) -> bool {
        !self.parameter_kinds.is_empty() || !self.result_kind.is_heap()
    }

    /// Fail-closed union of two custody contracts naming the same function
    /// (paired with `QCore.ContractUnion`).
    ///
    /// Primary custody positions (`parameters`, `result`, `parameter_kinds`,
    /// `result_kind`) must agree identically; orthogonal facets (`written`,
    /// `confined_writes`, `failure_uses`, `container_effects`, `counted_users`,
    /// `link_members`, `link_preconditions`, `interior_limited`,
    /// `simd_align_bytes`, `member_slot_outs`, `field_unchanged`,
    /// `ptr_nullness_handoffs`, `event_registrations`) union monotonically when
    /// compatible and refuse fail-closed on any contradiction.
    pub fn try_union(&self, other: &Self) -> Result<Self, ContractUnionConflict> {
        if self.parameters != other.parameters {
            return Err(ContractUnionConflict::ParameterModeMismatch);
        }
        if self.result != other.result {
            return Err(ContractUnionConflict::ReturnModeMismatch);
        }
        if self.parameter_kinds != other.parameter_kinds {
            return Err(ContractUnionConflict::ParameterKindMismatch);
        }
        if self.result_kind != other.result_kind {
            return Err(ContractUnionConflict::ResultKindMismatch);
        }

        let simd_align_bytes = match (self.simd_align_bytes, other.simd_align_bytes) {
            (None, x) | (x, None) => x,
            (Some(l), Some(r)) if l == r => Some(l),
            (Some(left), Some(right)) => {
                return Err(ContractUnionConflict::SimdAlignMismatch { left, right });
            }
        };

        let mut container_effects = self.container_effects.clone();
        for (&param, &effect) in &other.container_effects {
            if let Some(&existing) = container_effects.get(&param) {
                if existing != effect {
                    return Err(ContractUnionConflict::ContainerEffectConflict {
                        parameter: param,
                    });
                }
            } else {
                container_effects.insert(param, effect);
            }
        }

        let mut link_members = self.link_members.clone();
        for (&param, member) in &other.link_members {
            if let Some(existing) = link_members.get(&param) {
                if existing != member {
                    return Err(ContractUnionConflict::LinkMemberConflict { parameter: param });
                }
            } else {
                link_members.insert(param, member.clone());
            }
        }

        let mut link_preconditions = self.link_preconditions.clone();
        for (&param, precond) in &other.link_preconditions {
            if let Some(existing) = link_preconditions.get(&param) {
                if existing != precond {
                    return Err(ContractUnionConflict::LinkPreconditionConflict {
                        parameter: param,
                    });
                }
            } else {
                link_preconditions.insert(param, precond.clone());
            }
        }

        let counted_users = union_counted_users(&self.counted_users, &other.counted_users)?;

        let mut failure_uses = self.failure_uses.clone();
        failure_uses.extend(other.failure_uses.iter().copied());

        let mut confined_writes = self.confined_writes.clone();
        confined_writes.extend(other.confined_writes.iter().copied());

        let mut written = self.written.clone();
        written.extend(other.written.iter().copied());

        let mut realloc_reads_before_free = self.realloc_reads_before_free.clone();
        realloc_reads_before_free.extend(other.realloc_reads_before_free.iter().copied());

        let mut null_when_param_null = self.null_when_param_null.clone();
        null_when_param_null.extend(other.null_when_param_null.iter().copied());

        let mut interior_limited = self.interior_limited.clone();
        for effect in &other.interior_limited {
            if let Some(existing) = interior_limited
                .iter()
                .find(|e| e.parameter() == effect.parameter() && e.member() == effect.member())
            {
                if existing != effect {
                    return Err(ContractUnionConflict::InteriorLimitedConflict {
                        parameter: effect.parameter(),
                        member: effect.member().to_owned(),
                    });
                }
            } else {
                interior_limited.push(effect.clone());
            }
        }
        interior_limited.sort();
        interior_limited.dedup();

        let mut member_slot_outs = self.member_slot_outs.clone();
        for effect in &other.member_slot_outs {
            if let Some(existing) = member_slot_outs
                .iter()
                .find(|e| e.parameter == effect.parameter && e.field == effect.field)
            {
                if existing.nullable != effect.nullable {
                    return Err(ContractUnionConflict::MemberSlotOutConflict {
                        parameter: effect.parameter,
                        field: effect.field.clone(),
                    });
                }
            } else {
                member_slot_outs.push(effect.clone());
            }
        }
        member_slot_outs.sort();
        member_slot_outs.dedup();

        let mut field_unchanged = self.field_unchanged.clone();
        field_unchanged.extend(other.field_unchanged.iter().cloned());
        field_unchanged.sort();
        field_unchanged.dedup();

        let mut ptr_nullness_handoffs = self.ptr_nullness_handoffs.clone();
        for &effect in &other.ptr_nullness_handoffs {
            if let Some(existing) = ptr_nullness_handoffs
                .iter()
                .find(|e| e.param_index == effect.param_index)
            {
                if existing.nullable != effect.nullable {
                    return Err(ContractUnionConflict::PtrNullnessHandoffConflict {
                        parameter: effect.param_index,
                    });
                }
            } else {
                ptr_nullness_handoffs.push(effect);
            }
        }
        ptr_nullness_handoffs.sort();
        ptr_nullness_handoffs.dedup();

        let mut event_registrations = self.event_registrations.clone();
        for &effect in &other.event_registrations {
            if let Some(existing) = event_registrations
                .iter()
                .find(|e| e.loop_param == effect.loop_param && e.owner_param == effect.owner_param)
            {
                if existing.op != effect.op {
                    return Err(ContractUnionConflict::EventRegistrationConflict {
                        loop_param: effect.loop_param,
                        owner_param: effect.owner_param,
                    });
                }
            } else {
                event_registrations.push(effect);
            }
        }
        event_registrations.sort();
        event_registrations.dedup();

        let mut callback_return_outs = self.callback_return_outs.clone();
        for effect in &other.callback_return_outs {
            if let Some(existing) = callback_return_outs
                .iter()
                .find(|e| e.out_param == effect.out_param)
            {
                if existing != effect {
                    return Err(ContractUnionConflict::CallbackReturnOutConflict {
                        out_param: effect.out_param,
                    });
                }
            } else {
                callback_return_outs.push(effect.clone());
            }
        }
        callback_return_outs.sort();
        callback_return_outs.dedup();

        let mut conditional_releases = self.conditional_releases.clone();
        for &effect in &other.conditional_releases {
            if let Some(existing) = conditional_releases
                .iter()
                .find(|e| e.param_index == effect.param_index)
            {
                if *existing != effect {
                    return Err(ContractUnionConflict::ConditionalReleaseConflict {
                        parameter: effect.param_index,
                    });
                }
            } else {
                conditional_releases.push(effect);
            }
        }
        conditional_releases.sort();
        conditional_releases.dedup();

        let struct_field_arena_return = match (
            &self.struct_field_arena_return,
            &other.struct_field_arena_return,
        ) {
            (None, x) | (x, None) => x.clone(),
            (Some(left), Some(right)) if left == right => Some(left.clone()),
            (Some(_), Some(_)) => {
                return Err(ContractUnionConflict::StructFieldArenaReturnConflict);
            }
        };

        let multi_parent_borrow = match (&self.multi_parent_borrow, &other.multi_parent_borrow) {
            (None, x) | (x, None) => x.clone(),
            (Some(left), Some(right)) if left == right => Some(left.clone()),
            (Some(_), Some(_)) => {
                return Err(ContractUnionConflict::MultiParentBorrowConflict);
            }
        };

        let errno_write_set = match (&self.errno_write_set, &other.errno_write_set) {
            (None, x) | (x, None) => x.clone(),
            (Some(left), Some(right)) if left == right => Some(left.clone()),
            (Some(_), Some(_)) => {
                return Err(ContractUnionConflict::ErrnoWriteSetConflict);
            }
        };

        Ok(Self {
            parameters: self.parameters.clone(),
            result: self.result,
            parameter_kinds: self.parameter_kinds.clone(),
            result_kind: self.result_kind,
            container_effects,
            counted_users,
            link_members,
            failure_uses,
            link_preconditions,
            confined_writes,
            written,
            interior_limited,
            simd_align_bytes,
            member_slot_outs,
            field_unchanged,
            ptr_nullness_handoffs,
            event_registrations,
            callback_return_outs,
            conditional_releases,
            struct_field_arena_return,
            multi_parent_borrow,
            errno_write_set,
            realloc_reads_before_free,
            null_when_param_null,
        })
    }
}

/// Fail-closed conflict reason returned by [`ResourceFunctionContract::try_union`]
/// (mirrors `QCore.ContractUnion.UnionConflict`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractUnionConflict {
    ParameterModeMismatch,
    ReturnModeMismatch,
    ParameterKindMismatch,
    ResultKindMismatch,
    ContainerEffectConflict {
        parameter: usize,
    },
    CountedUserConflict,
    LinkMemberConflict {
        parameter: usize,
    },
    LinkPreconditionConflict {
        parameter: usize,
    },
    InteriorLimitedConflict {
        parameter: usize,
        member: String,
    },
    SimdAlignMismatch {
        left: u32,
        right: u32,
    },
    MemberSlotOutConflict {
        parameter: usize,
        field: String,
    },
    PtrNullnessHandoffConflict {
        parameter: usize,
    },
    EventRegistrationConflict {
        loop_param: usize,
        owner_param: usize,
    },
    CallbackReturnOutConflict {
        out_param: usize,
    },
    ConditionalReleaseConflict {
        parameter: usize,
    },
    StructFieldArenaReturnConflict,
    MultiParentBorrowConflict,
    ErrnoWriteSetConflict,
}

impl std::fmt::Display for ContractUnionConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ParameterModeMismatch => write!(f, "conflicting parameter custody modes"),
            Self::ReturnModeMismatch => write!(f, "conflicting return custody modes"),
            Self::ParameterKindMismatch => write!(f, "conflicting parameter resource kinds"),
            Self::ResultKindMismatch => write!(f, "conflicting result resource kinds"),
            Self::ContainerEffectConflict { parameter } => {
                write!(f, "conflicting container effect on parameter {parameter}")
            }
            Self::CountedUserConflict => write!(f, "conflicting counted-user clauses"),
            Self::LinkMemberConflict { parameter } => {
                write!(f, "conflicting link member on parameter {parameter}")
            }
            Self::LinkPreconditionConflict { parameter } => {
                write!(f, "conflicting link precondition on parameter {parameter}")
            }
            Self::InteriorLimitedConflict { parameter, member } => {
                write!(
                    f,
                    "conflicting interior-limited effect on parameter {parameter}.{member}"
                )
            }
            Self::SimdAlignMismatch { left, right } => {
                write!(f, "conflicting SIMD alignment ({left} vs {right})")
            }
            Self::MemberSlotOutConflict { parameter, field } => {
                write!(
                    f,
                    "conflicting member-slot out clause on parameter {parameter}->{field}"
                )
            }
            Self::PtrNullnessHandoffConflict { parameter } => {
                write!(
                    f,
                    "conflicting pointer-nullness handoff on parameter {parameter}"
                )
            }
            Self::EventRegistrationConflict {
                loop_param,
                owner_param,
            } => {
                write!(
                    f,
                    "conflicting event registration op for loop parameter {loop_param} and owner parameter {owner_param}"
                )
            }
            Self::CallbackReturnOutConflict { out_param } => {
                write!(
                    f,
                    "conflicting callback-return out-param effect on parameter {out_param}"
                )
            }
            Self::ConditionalReleaseConflict { parameter } => {
                write!(
                    f,
                    "conflicting conditional-release effect on parameter {parameter}"
                )
            }
            Self::StructFieldArenaReturnConflict => {
                write!(
                    f,
                    "conflicting struct-field arena-conditional return effect"
                )
            }
            Self::MultiParentBorrowConflict => {
                write!(f, "conflicting multi-parent borrow return effect")
            }
            Self::ErrnoWriteSetConflict => {
                write!(f, "conflicting errno write-set clause")
            }
        }
    }
}

fn union_counted_users(
    left: &CountedUserClauses,
    right: &CountedUserClauses,
) -> Result<CountedUserClauses, ContractUnionConflict> {
    let left_active = !left.effects.is_empty() || !left.exits.is_empty();
    let right_active = !right.effects.is_empty() || !right.exits.is_empty();
    if (left.neutral && right_active) || (right.neutral && left_active) {
        return Err(ContractUnionConflict::CountedUserConflict);
    }

    let mut effects = left.effects.clone();
    for (&param, op) in &right.effects {
        if let Some(existing) = effects.get(&param) {
            if existing != op {
                return Err(ContractUnionConflict::CountedUserConflict);
            }
        } else {
            effects.insert(param, op.clone());
        }
    }

    let mut exits = left.exits.clone();
    for exit in &right.exits {
        if let Some(existing) = exits.iter().find(|e| {
            e.parameter == exit.parameter && e.returned == exit.returned && e.guard == exit.guard
        }) {
            if existing.delta != exit.delta || existing.unchecked_drop != exit.unchecked_drop {
                return Err(ContractUnionConflict::CountedUserConflict);
            }
        } else {
            exits.push(exit.clone());
        }
    }
    exits.sort();
    exits.dedup();

    Ok(CountedUserClauses {
        effects,
        neutral: left.neutral || right.neutral,
        exits,
    })
}

impl From<ResourceApiKind> for ResourceFunctionContract {
    fn from(kind: ResourceApiKind) -> Self {
        match kind {
            ResourceApiKind::Acquire => {
                Self::new([], ResourceReturnMode::Owned { nullable: false })
            }
            ResourceApiKind::Release => Self::new(
                [ResourceParameterMode::Released { nullable: false }],
                ResourceReturnMode::None,
            ),
            ResourceApiKind::Escape => Self::new(
                [ResourceParameterMode::Consumed { nullable: false }],
                ResourceReturnMode::None,
            ),
            ResourceApiKind::Neutral => Self::default(),
        }
    }
}

/// How much trust a [`ResourceFunctionContract`] carries.
///
/// The three producers of a contract — a loaded `.qcore` module, the C
/// gateway's interprocedural inference (W4 of `docs/GENERALIZATION_PLAN.md`),
/// and a verifier plugin — emit the *same* data with different trust labels.
/// The label is not a verdict: `Declared` is a trusted assumption that no
/// checker discharged, `InferredValidated` records that the gateway re-ran its
/// intraprocedural analyzer against the summary, and `Proposed` is unchecked
/// until the certificate firewall validates it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractTrust {
    /// Loaded from a trusted `.qcore` contract module. An assumption.
    Declared,
    /// Inferred from a function body and validated by re-running the
    /// intraprocedural analyzer against the inferred summary.
    InferredValidated,
    /// Proposed by a verifier plugin. Unchecked until the core validates it;
    /// never sufficient on its own for a `Safe` verdict.
    Proposed,
    /// Card W45-CONTRACT-DEFERRED-REVIEW: a declared contract whose text marks
    /// it, or one of its clauses, as **awaiting human review**
    /// (`resource_review_pending`, contract spec §C06).
    ///
    /// It is loaded and validated total-or-reject exactly like a declared
    /// contract, but it is neither an assumption nor evidence: it justifies
    /// neither `Safe` nor `Unsafe`, and no validation can promote it. It
    /// differs from [`Self::Proposed`] on both counts — a proposal awaits the
    /// *core's* validation and is only barred from justifying `Safe`. A person
    /// resolves it by editing the text, which changes its digest.
    PendingHumanReview,
}

/// Which part of a declaration a review marker defers (card
/// W45-CONTRACT-DEFERRED-REVIEW).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "scope")]
pub enum ReviewScope {
    /// `requires resource_review_pending("REASON");` — the whole contract.
    Contract,
    /// `ensures normal resource_review_pending(CLAUSE, "REASON");` — one
    /// clause, recorded as its canonical text (`ensures normal CLAUSE`).
    Clause { clause: String },
}

/// What resolving a review marker takes (card
/// W47-REVIEW-HOLD-CONCRETE-REASON, contract spec §C06.1): read from the
/// marker's structure, never from its reason's prose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewDisposition {
    /// A plain marker: the resolution it offers is a person's review and then
    /// unwrapping the clause (or contract) as written.
    #[default]
    AcceptableAsWrittenAfterReview,
    /// `…, rewrite_before_acceptance)`: the marker's author states that the
    /// text as written is not what the body does, so unwrapping it is not a
    /// resolution; the text must be rewritten first.
    MustBeRewrittenBeforeAcceptance,
}

impl ReviewDisposition {
    /// The published category spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AcceptableAsWrittenAfterReview => "acceptable-as-written-after-review",
            Self::MustBeRewrittenBeforeAcceptance => "must-be-rewritten-before-acceptance",
        }
    }

    /// `true` for the default (plain) marker; its serialized form omits the
    /// field, so every environment written before the card is byte-identical.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::AcceptableAsWrittenAfterReview
    }
}

/// One review marker as written: what it defers, why, and who owns it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ReviewDeferral {
    #[serde(flatten)]
    pub scope: ReviewScope,
    /// The mandatory free-text reason, exactly as the string literal spells it.
    pub reason: String,
    /// The optional reviewer or owner, exactly as its string literal spells it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Card W47-REVIEW-HOLD-CONCRETE-REASON: whether the marker's author
    /// states that the text must be rewritten before it can be accepted.
    #[serde(default, skip_serializing_if = "ReviewDisposition::is_plain")]
    pub disposition: ReviewDisposition,
}

/// A declared contract that is withheld because it awaits human review (card
/// W45-CONTRACT-DEFERRED-REVIEW, contract spec §C06).
///
/// The loader validates the declaration in full — every mode, kind and ABI
/// rule — and records the contract it *would* apply, so the text is checked,
/// digested and visible. It is deliberately **not** an entry of
/// [`ResourceContracts::functions`], so a consumer that knows nothing of
/// review markers sees an uncontracted callee: the fail-closed default.
/// Consumers that know of it attribute the refusal to the pending review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingHumanReview {
    /// Always [`ContractTrust::PendingHumanReview`]; carried so that the
    /// serialized record states its own status.
    pub trust: ContractTrust,
    /// The retained source-assumption key of the module that declares it.
    pub module: String,
    /// The contract the declaration states, withheld from every consumer.
    pub contract: ResourceFunctionContract,
    /// Every marker the declaration carries, in clause order: either one
    /// contract-level marker or one or more clause-level markers.
    pub deferrals: Vec<ReviewDeferral>,
}

/// One custody summary with its provenance. Inferred summaries, loaded
/// contracts, and provider proposals share this record shape so a consumer
/// can route them by trust label rather than by origin-specific types.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ResourceSummaryRecord {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lifetime_holder_frames: Vec<crate::loop_lifetime::HolderFrame>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lifetime_effects: Vec<crate::loop_lifetime::ForwardedLifetime>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lifetime_removals: Vec<crate::retained_by::Removal>,
    pub function: String,
    pub trust: ContractTrust,
    pub contract: ResourceFunctionContract,
}

impl ResourceSummaryRecord {
    #[must_use]
    pub fn new(
        function: impl Into<String>,
        trust: ContractTrust,
        contract: ResourceFunctionContract,
    ) -> Self {
        Self {
            function: function.into(),
            trust,
            contract,
            lifetime_effects: Vec::new(),
            lifetime_removals: Vec::new(),
            lifetime_holder_frames: Vec::new(),
        }
    }
}

/// The identity of one contract module on a published load path (card
/// **CONTRACT-INHERIT**): which crate, at which version, published which
/// module, with which exact bytes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ContractModuleIdentity {
    /// The owning crate's package name.
    pub crate_name: String,
    /// The owning crate's version.
    pub crate_version: String,
    /// The module's logical path under the crate's `contracts/` tree.
    pub module: String,
    /// SHA-256 of the module's source text as written.
    pub sha256: String,
}

/// One module an inheriting module reached through `#include`, retained with
/// its exact text so the elaboration can be replayed without a load path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncludedContractModule {
    pub identity: ContractModuleIdentity,
    pub source: String,
}

/// One step of an inheritance chain: the parent declaration and the module
/// that declares it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ContractInheritanceLink {
    pub declaration: String,
    pub module: ContractModuleIdentity,
}

/// The provenance of one selected module that uses contract inclusion or
/// inheritance (card **CONTRACT-INHERIT**).
///
/// The environment's source assumption for that module is its **elaborated**
/// text: the text a person would have written by hand. This record says where
/// each inherited contract came from, and retains every text needed to
/// reproduce the elaboration, so a certificate checker can replay it and a
/// reviewer can read the chain. An inherited contract is a trusted assumption
/// of the same strength as a hand-written one; this record is its provenance,
/// not evidence that it is true.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractInclusionEvidence {
    /// The selected module itself.
    pub module: ContractModuleIdentity,
    /// The selected module's text as written, directives included.
    pub source: String,
    /// Every module reached through `#include`, transitively, keyed by its
    /// `crate:module` target spelling.
    pub included: BTreeMap<String, IncludedContractModule>,
    /// For each inheriting declaration, its chain from the immediate parent to
    /// the declaration whose contract is written out.
    pub inherited: BTreeMap<String, Vec<ContractInheritanceLink>>,
    /// Card **R130-INSTANCE-TRAIT** (contract specification §C04.23): for each
    /// declaration that binds a custody trait (`quant #via TRAIT;`), the trait
    /// and impl it resolved to and which items the impl supplied. Omitted
    /// when empty, so every record before the card serializes as it did.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trait_bindings: BTreeMap<String, ContractTraitBinding>,
}

/// Card **R130-INSTANCE-TRAIT** (§C04.23): how one declaration's
/// `quant #via TRAIT;` resolved. The elaborated clauses are in the
/// environment's source assumption; this is their provenance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractTraitBinding {
    /// The trait's name and the `crate:module` key of the module declaring it.
    pub trait_name: String,
    pub trait_module: String,
    /// The capability the trait refines (`resource_registration`).
    pub capability: String,
    /// The `crate:module` key of the module holding the one impl.
    pub impl_module: String,
    /// Every item's resolved value, by item name.
    pub items: BTreeMap<String, String>,
    /// The items the impl supplied: a required item, or an override of an
    /// item the trait marks `quant #overwritable;`. Every other item took the
    /// trait's default.
    pub supplied: Vec<String>,
    /// `quant #note` texts the trait and the impl attach, in order: inert
    /// documentation, never part of the contract and never read by a
    /// consumer. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// `quant #inject` clauses the trait and the impl attach, in order, as
    /// appended to the elaborated contract (where they load like any
    /// declared clause). Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub injected: Vec<String>,
}

/// Independently expected home identity for one conditional cross-unit import.
/// The audit derives this from its pinned configured home, and the caller's
/// trust-context hash binds it separately from the certificate's home witness.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossUnitImportIdentity {
    pub raw_source_sha256: String,
    pub preprocessed_source_sha256: String,
    pub scope_evidence_sha256: String,
    pub analysis_request_sha256: String,
    pub environment_sha256: String,
}

/// Card **CROSS-UNIT-OBLIGATION-CARRY** (rule 4c, amended): one residual
/// obligation of an imported home row, a rule package's named premise the
/// home's `Safe` row rests on. The caller's rows that reach the import carry
/// it among their assumptions; the certificate check compares it with the
/// replayed home.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CrossUnitObligation {
    /// The gateway rule whose package admission rests on the premise.
    pub rule: String,
    /// The premise's name.
    pub name: String,
}

/// Card **CROSS-UNIT-RELATIONAL-IMPORT** (rule 4c, amended): the standing of
/// one declaration an imported relational disposition rests on, as an
/// environment holds it: its ordinary contract and its declared return-code
/// disposition (either may be absent).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossUnitBaseStanding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<ResourceFunctionContract>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relational: Option<crate::relational_post::RelationalContract>,
}

/// Card **CROSS-UNIT-RELATIONAL-IMPORT** (rule 4c, amended): a home's
/// validated relational disposition (rule 11r's exit-specific route or rule
/// 12s's forwarding route) imported into a caller unit, with the standing,
/// in the home's environment, of every declaration its home row calls (for
/// a forwarding home, the base declaration it forwards). The certificate
/// check replays the home and compares the whole record; a caller whose
/// environment holds any base differently withdraws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossUnitRelationalImport {
    pub contract: crate::relational_post::RelationalContract,
    pub bases: BTreeMap<String, CrossUnitBaseStanding>,
}

/// One declared literal-argument premise on a multi-arm contract
/// (card **ONIGMO-REGION-FREE-ARRAYS-ARM**, §C04.5).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LiteralArmPremise {
    pub parameter: usize,
    pub literal: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pointer: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nonnull: bool,
}

/// One arm of a multi-arm literal-argument contract: the premises that select
/// this arm and the plain custody contract applied when all of them hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiteralArmContract {
    pub premises: Vec<LiteralArmPremise>,
    pub contract: ResourceFunctionContract,
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceContracts {
    /// Card MEASURE-LOOKUP-RECORD-REUSE: the lookup recorder attached to this
    /// instance and its clones, if any ([`Self::with_lookup_recorder`]).
    /// Never serialized or deserialized, equal to every other slot, absent
    /// from `Debug`; first, so an equality comparison records its read.
    #[serde(skip_deserializing, skip_serializing_if = "RecorderSlot::serialized")]
    lookups: RecorderSlot,
    functions: BTreeMap<String, ResourceFunctionContract>,
    /// Validated summaries imported from another translation unit.  These are
    /// never declared contracts: a gateway certificate must carry and replay
    /// the home body and the explicit link-resolution premise for each entry.
    /// An empty map preserves the historical serialized environment.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    inferred_imports: BTreeMap<String, ResourceFunctionContract>,
    /// Expected identities of those imports. Included in the caller's audit
    /// trust hash, so a changed home cannot replay by changing its own digest.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cross_unit_import_identities: BTreeMap<String, CrossUnitImportIdentity>,
    /// Card CROSS-UNIT-OBLIGATION-CARRY: the residual obligations of those
    /// imports whose home rows carry any, keyed like the imports. Omitted
    /// when empty, so every environment without one serializes as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cross_unit_import_obligations: BTreeMap<String, BTreeSet<CrossUnitObligation>>,
    /// Card CROSS-UNIT-RELATIONAL-IMPORT: the relational dispositions of
    /// imported homes whose summary is one, keyed like the imports and
    /// disjoint from `inferred_imports`. Omitted when empty, so every
    /// environment without one serializes as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cross_unit_relational_imports: BTreeMap<String, CrossUnitRelationalImport>,
    /// SHA-256 of the caller-supplied linked-program resolution table. This
    /// is a named assumption, bound into audit trust-context identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link_resolution_sha256: Option<String>,
    // Exact trusted inputs travel with the environment into safety certificates.
    source_assumptions: BTreeMap<String, String>,
    /// Card CONTRACT-INHERIT: provenance of every selected module that used
    /// contract inclusion, keyed like `source_assumptions`. Omitted from the
    /// serialized form when empty, so every environment without inclusion
    /// serializes byte-for-byte as it did before the card.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    inclusion_evidence: BTreeMap<String, ContractInclusionEvidence>,
    /// Card W45-CONTRACT-DEFERRED-REVIEW: declarations awaiting human review,
    /// keyed by function name and disjoint from `functions`. Omitted when
    /// empty, so every environment without a marker serializes byte for byte
    /// as it did before the card.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pending_review: BTreeMap<String, PendingHumanReview>,
    /// Card W45-CONTRACT-REVISION-MODE: the revision markers of every
    /// declaration that carries one, keyed by function name. A declaration
    /// absent here is pinned by default. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    revision: BTreeMap<String, crate::contract_revision::DeclaredRevision>,
    /// Card W45-CONTRACT-REVISION-MODE: pinned declarations withheld because
    /// the audited source does not match their lock, keyed by function name
    /// and disjoint from `functions`. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pin_mismatch: BTreeMap<String, crate::contract_revision::PinMismatch>,
    /// Card W45-REVISION-PIN-ROUTES: declarations carrying an explicit
    /// `pinned` revision marker whose pin was evaluated and matched against an
    /// audited source by `qcore_audit::contract_revision::apply_pins`. Omitted
    /// when empty, so every environment without one serializes byte for byte
    /// as it did before the card.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    evaluated_pins: BTreeSet<String>,
    /// Card OPENSSL-PROVIDER-PLUGIN: the library version range of every
    /// declaration that states one (`resource_library_version`), keyed by
    /// function name. Omitted when empty, so every environment without one
    /// serializes byte for byte as it did before the card.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    library_version: BTreeMap<String, crate::library_version::LibraryVersionBound>,
    /// Card QUIRIN-AUDIT-CONNECT (contract spec C15.2): the declared
    /// cross-crate contract dependencies of every declaration that states one
    /// (`resource_contract_dependency`), keyed by function name, each with
    /// an empty dependent crate (the module's owner is known only on a load
    /// path). Omitted when empty, so every environment without one
    /// serializes byte for byte as it did before the card.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    contract_dependency: BTreeMap<String, Vec<crate::connect::DeclaredDependency>>,
    /// Card W45-REFUTED-CONTRACT-WITHDRAWAL: declarations some analysed body
    /// refutes, found by an audit's first phase (contract spec §C06.4). Unlike
    /// a pin mismatch the declaration stays in `functions`, so its own body is
    /// still checked against it; every call site outside that body is held.
    /// Omitted when empty, so every environment without a refutation
    /// serializes byte for byte as it did before the card.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    refuted_by_body: crate::contract_refutation::RefutationTable,
    /// Card W45-REVIEW-HOLD-CROSS-UNIT-REFUTATION: declarations withheld for a
    /// human act (`pending_review` or `pin_mismatch`) whose defining unit's
    /// body refutes them when checked in force. Applied when
    /// [`Self::with_human_holds_in_force`] lifts the holds so cross-unit
    /// callers withdraw from `Pending` to `Unknown`. Omitted when empty, so
    /// every environment without one serializes byte for byte as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    held_refuted_by_body: crate::contract_refutation::RefutationTable,
    /// Card CG23-RELATIONAL-POSTCONDITIONS: return-code dispositions, keyed
    /// by function name and disjoint from `functions`, so a consumer that
    /// knows nothing of them sees an uncontracted callee. Omitted when empty,
    /// so every environment without one serializes byte for byte as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    relational: BTreeMap<String, crate::relational_post::RelationalContract>,
    /// Inline `quant variant { ... };` contracts (§C04.13.2a), keyed by
    /// function name and disjoint from `functions`, so unaware consumers see
    /// an uncontracted callee. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    quant_variants: BTreeMap<String, crate::quant_variant_contract::QuantVariantContract>,
    /// Card CALLEE-RETENTION-CLASS1: declarations with retention clauses
    /// (§C04.14), keyed by function name and disjoint from `functions`, so a
    /// consumer that knows nothing of retention sees an uncontracted callee and
    /// never reads a retained pointer as borrowed. Omitted when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    retaining: BTreeMap<String, crate::retained_by::RetainingContract>,
    /// S3-only declarations. Unaware raw retaining-table consumers cannot
    /// project away conditional prerequisites through another effect route.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    guarded_retaining: BTreeMap<String, crate::retained_by::RetainingContract>,
    /// Declaration identity survives withdrawal; it grants no prerequisite
    /// or effect, and prevents an ordinary summary from erasing its interface.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    declared_guarded: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    inferred_lifetimes: BTreeMap<String, crate::loop_lifetime::InferredLifetimeSummary>,
    /// Cross-unit effects remain separate from ordinary borrowed imports.
    /// Gateway admission replays the exact home before consuming these records.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    lifetime_imports: BTreeMap<String, crate::loop_lifetime::InferredLifetimeSummary>,
    /// Card CELL-PROTOCOL-RELEASE-WINDOW-FRAMES (gateway rule 38g, C06.1):
    /// set only by [`Self::with_human_holds_in_force`], the environment a
    /// human act would produce by accepting every declared callee frame as
    /// written. Omitted when false, so every environment serializes as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cell_frames_accepted: bool,
    /// Card CONTRACT-SUPERSESSION (contract spec §C06.6): per function, the
    /// declarations a newer-stamped declaration superseded, retained with
    /// their texts. The declaration in force is the function's ordinary entry.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    superseded: BTreeMap<String, Vec<crate::contract_supersession::SupersededDeclaration>>,
    /// Card CONTRACT-SUPERSESSION: functions declared by more than one module
    /// whose stamps do not decide between them. None of them is in force in
    /// any table; every call relying on one is held (`contract-conflict`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    contract_conflict: BTreeMap<String, crate::contract_supersession::ContractConflict>,
    /// Card CELL-GUARD-RESULT-RANGE-CHECKED (contract spec C09.4, gateway rule
    /// 38e): the pin-derived integer result sets of the bounds environment an
    /// audit route installed, with their standing; rule 38 reads one only
    /// while it is in force. Omitted when empty, so every environment without
    /// one serializes byte for byte as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    result_ranges: BTreeMap<String, crate::result_range::ResultRangeFact>,
    /// Card MEMBER-EFFECT-SUMMARY (gateway rule 38j): the validated contracts
    /// of the bodies that release members through a formal they keep, each
    /// with its member effect. Never in [`Self::functions`]: only the
    /// direct-call route that applies the effect reads one. Omitted when
    /// empty, so every environment without one serializes as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    member_effects: BTreeMap<String, crate::member_effect::MemberEffectSummary>,
    /// Card OUT-SLOT-CONDITIONAL-DELIVERY (gateway rule 85): the validated
    /// keep-or-deliver summaries of in-out slots. Never in [`Self::functions`]:
    /// only the direct-call route that branches on the slot reads one. Omitted
    /// when empty, so every environment without one serializes as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    keep_or_deliver: BTreeMap<String, crate::keep_or_deliver::KeepOrDeliverSummary>,
    /// Card **R130-CFL-ARENA-EXT** (§C04.3.7, gateway rule 111): the
    /// `resource_return_owned_unless` declarations, keyed by function name
    /// and disjoint from `functions`. Never in [`Self::functions`]: only the
    /// direct-call route that resolves the arm reads one. Omitted when empty,
    /// so every environment without one serializes as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    owned_unless: BTreeMap<String, crate::owned_unless::OwnedUnlessContract>,
    /// Card **ONIGMO-REGION-FREE-ARRAYS-ARM** (§C04.5): functions declared
    /// with multiple pairwise-disjoint `resource_literal_argument` arms, keyed
    /// by function name and disjoint from `functions` so unaware consumers
    /// fail closed (seeing an uncontracted callee). Omitted when empty, so
    /// every environment without multi-arm declarations serializes as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    literal_arms: BTreeMap<String, Vec<LiteralArmContract>>,
    /// Card **CUSTODY-BREAKAGE-HELPER-ADOPTION**: derived helper adoption
    /// summaries, keyed by function name and disjoint from `functions`. Never
    /// in [`Self::functions`]: every consumer that does not read helper
    /// adoption sees an uncontracted callee (rule 74a / 74aa). Omitted when
    /// empty, so every environment without one serializes as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    helper_adoptions: BTreeMap<String, crate::helper_adoption::HelperAdoptionContract>,
    /// Card **OUT-PARAM-ON-RETURN-INIT** (§C04.13.3, gateway rule 123): the
    /// return-correlated writes a declaration states, keyed by function name.
    /// Never custody: the name keeps its entry in whichever custody table it
    /// has, and only the source review's initialization check reads this one.
    /// Omitted when empty, so every environment without one serializes as
    /// before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    written_on_return: BTreeMap<String, Vec<crate::relational_post::WrittenOnReturn>>,
    /// Every platform-scoped declaration (`[[quant #platform ...]]`), for
    /// functions whose C ABI differs across target platforms (e.g., POSIX
    /// `socket`/`send`/`recv` vs Winsock2 `SOCKET` on Windows) and for those
    /// only some platforms have. None of them is in another table until
    /// [`Self::specialize_for_target`] puts the one its target admits there
    /// (card PLATFORM-ONLY-DECLARATION-SCOPE). Omitted when empty so every
    /// environment without one serializes byte-for-byte as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    platform_functions: BTreeMap<String, Vec<PlatformScopedContract>>,
    /// Target triple active on a target-specialized clone produced by
    /// [`Self::specialize_for_target`]. Omitted when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_target: Option<String>,
}

/// Card **UNIT-FINAL-ROWS-REBUILD-CFG**: a value-compared snapshot of a
/// [`ResourceContracts`] restricted to the names and scalars (plus any
/// handled per-table whole reads) that a CFG build actually read.
///
/// Comparing against another [`ResourceContracts`] via [`Self::matches`]
/// records no reads and checks exact value equality on every queried name
/// (both hits and misses), every scalar, the lookup-recorder identity, and any
/// whole table that was read.
#[derive(Clone)]
pub struct RestrictedEnvironment {
    lookups: RecorderSlot,
    names: BTreeSet<String>,
    functions: BTreeMap<String, ResourceFunctionContract>,
    inferred_imports: BTreeMap<String, ResourceFunctionContract>,
    cross_unit_import_identities: BTreeMap<String, CrossUnitImportIdentity>,
    cross_unit_import_obligations: BTreeMap<String, BTreeSet<CrossUnitObligation>>,
    cross_unit_relational_imports: BTreeMap<String, CrossUnitRelationalImport>,
    link_resolution_sha256: Option<String>,
    pending_review: BTreeMap<String, PendingHumanReview>,
    revision: BTreeMap<String, crate::contract_revision::DeclaredRevision>,
    pin_mismatch: BTreeMap<String, crate::contract_revision::PinMismatch>,
    evaluated_pins: BTreeSet<String>,
    library_version: BTreeMap<String, crate::library_version::LibraryVersionBound>,
    contract_dependency: BTreeMap<String, Vec<crate::connect::DeclaredDependency>>,
    refuted_by_body: crate::contract_refutation::RefutationTable,
    held_refuted_by_body: crate::contract_refutation::RefutationTable,
    relational: BTreeMap<String, crate::relational_post::RelationalContract>,
    quant_variants: BTreeMap<String, crate::quant_variant_contract::QuantVariantContract>,
    retaining: BTreeMap<String, crate::retained_by::RetainingContract>,
    guarded_retaining: BTreeMap<String, crate::retained_by::RetainingContract>,
    declared_guarded: BTreeSet<String>,
    inferred_lifetimes: BTreeMap<String, crate::loop_lifetime::InferredLifetimeSummary>,
    lifetime_imports: BTreeMap<String, crate::loop_lifetime::InferredLifetimeSummary>,
    cell_frames_accepted: bool,
    superseded: BTreeMap<String, Vec<crate::contract_supersession::SupersededDeclaration>>,
    contract_conflict: BTreeMap<String, crate::contract_supersession::ContractConflict>,
    result_ranges: BTreeMap<String, crate::result_range::ResultRangeFact>,
    member_effects: BTreeMap<String, crate::member_effect::MemberEffectSummary>,
    keep_or_deliver: BTreeMap<String, crate::keep_or_deliver::KeepOrDeliverSummary>,
    owned_unless: BTreeMap<String, crate::owned_unless::OwnedUnlessContract>,
    literal_arms: BTreeMap<String, Vec<LiteralArmContract>>,
    helper_adoptions: BTreeMap<String, crate::helper_adoption::HelperAdoptionContract>,
    written_on_return: BTreeMap<String, Vec<crate::relational_post::WrittenOnReturn>>,
    platform_functions: BTreeMap<String, Vec<PlatformScopedContract>>,
    active_target: Option<String>,
    whole_relational: Option<BTreeMap<String, crate::relational_post::RelationalContract>>,
    whole_quant_variants:
        Option<BTreeMap<String, crate::quant_variant_contract::QuantVariantContract>>,
    whole_retaining: Option<BTreeMap<String, crate::retained_by::RetainingContract>>,
    whole_guarded_retaining: Option<BTreeMap<String, crate::retained_by::RetainingContract>>,
    whole_inferred_lifetimes:
        Option<BTreeMap<String, crate::loop_lifetime::InferredLifetimeSummary>>,
    whole_lifetime_imports: Option<BTreeMap<String, crate::loop_lifetime::InferredLifetimeSummary>>,
    whole_member_effects: Option<BTreeMap<String, crate::member_effect::MemberEffectSummary>>,
    whole_keep_or_deliver: Option<BTreeMap<String, crate::keep_or_deliver::KeepOrDeliverSummary>>,
    whole_owned_unless: Option<BTreeMap<String, crate::owned_unless::OwnedUnlessContract>>,
    whole_literal_arms: Option<BTreeMap<String, Vec<LiteralArmContract>>>,
    whole_helper_adoptions:
        Option<BTreeMap<String, crate::helper_adoption::HelperAdoptionContract>>,
}

impl RestrictedEnvironment {
    /// Whether `other` agrees with this restricted snapshot on the lookup
    /// recorder, every scalar, every queried name (hits and misses) across
    /// every name-keyed table, and any per-table whole-map reads recorded when
    /// this snapshot was taken. Not a consumer read: records nothing.
    #[must_use]
    pub fn matches(&self, other: &ResourceContracts) -> bool {
        let ResourceContracts {
            lookups,
            functions,
            inferred_imports,
            cross_unit_import_identities,
            cross_unit_import_obligations,
            cross_unit_relational_imports,
            link_resolution_sha256,
            source_assumptions: _,
            inclusion_evidence: _,
            pending_review,
            revision,
            pin_mismatch,
            evaluated_pins,
            library_version,
            contract_dependency,
            refuted_by_body,
            held_refuted_by_body,
            relational,
            quant_variants,
            retaining,
            guarded_retaining,
            declared_guarded,
            inferred_lifetimes,
            lifetime_imports,
            cell_frames_accepted,
            superseded,
            contract_conflict,
            result_ranges,
            member_effects,
            keep_or_deliver,
            owned_unless,
            literal_arms,
            helper_adoptions,
            written_on_return,
            platform_functions,
            active_target,
        } = other;

        if !self.lookups.same_recorder(lookups)
            || self.link_resolution_sha256 != *link_resolution_sha256
            || self.cell_frames_accepted != *cell_frames_accepted
            || self.active_target != *active_target
        {
            return false;
        }
        if self
            .whole_relational
            .as_ref()
            .is_some_and(|whole| whole != relational)
            || self
                .whole_quant_variants
                .as_ref()
                .is_some_and(|whole| whole != quant_variants)
            || self
                .whole_retaining
                .as_ref()
                .is_some_and(|whole| whole != retaining)
            || self
                .whole_guarded_retaining
                .as_ref()
                .is_some_and(|whole| whole != guarded_retaining)
            || self
                .whole_inferred_lifetimes
                .as_ref()
                .is_some_and(|whole| whole != inferred_lifetimes)
            || self
                .whole_lifetime_imports
                .as_ref()
                .is_some_and(|whole| whole != lifetime_imports)
            || self
                .whole_member_effects
                .as_ref()
                .is_some_and(|whole| whole != member_effects)
            || self
                .whole_keep_or_deliver
                .as_ref()
                .is_some_and(|whole| whole != keep_or_deliver)
            || self
                .whole_owned_unless
                .as_ref()
                .is_some_and(|whole| whole != owned_unless)
            || self
                .whole_literal_arms
                .as_ref()
                .is_some_and(|whole| whole != literal_arms)
            || self
                .whole_helper_adoptions
                .as_ref()
                .is_some_and(|whole| whole != helper_adoptions)
        {
            return false;
        }
        self.names.iter().all(|name| {
            self.functions.get(name) == functions.get(name)
                && self.inferred_imports.get(name) == inferred_imports.get(name)
                && self.cross_unit_import_identities.get(name)
                    == cross_unit_import_identities.get(name)
                && self.cross_unit_import_obligations.get(name)
                    == cross_unit_import_obligations.get(name)
                && self.cross_unit_relational_imports.get(name)
                    == cross_unit_relational_imports.get(name)
                && self.pending_review.get(name) == pending_review.get(name)
                && self.revision.get(name) == revision.get(name)
                && self.pin_mismatch.get(name) == pin_mismatch.get(name)
                && self.evaluated_pins.contains(name) == evaluated_pins.contains(name)
                && self.library_version.get(name) == library_version.get(name)
                && self.contract_dependency.get(name) == contract_dependency.get(name)
                && self.refuted_by_body.get(name) == refuted_by_body.get(name)
                && self.held_refuted_by_body.get(name) == held_refuted_by_body.get(name)
                && self.relational.get(name) == relational.get(name)
                && self.quant_variants.get(name) == quant_variants.get(name)
                && self.retaining.get(name) == retaining.get(name)
                && self.guarded_retaining.get(name) == guarded_retaining.get(name)
                && self.declared_guarded.contains(name) == declared_guarded.contains(name)
                && self.inferred_lifetimes.get(name) == inferred_lifetimes.get(name)
                && self.lifetime_imports.get(name) == lifetime_imports.get(name)
                && self.superseded.get(name) == superseded.get(name)
                && self.contract_conflict.get(name) == contract_conflict.get(name)
                && self.result_ranges.get(name) == result_ranges.get(name)
                && self.member_effects.get(name) == member_effects.get(name)
                && self.keep_or_deliver.get(name) == keep_or_deliver.get(name)
                && self.owned_unless.get(name) == owned_unless.get(name)
                && self.literal_arms.get(name) == literal_arms.get(name)
                && self.helper_adoptions.get(name) == helper_adoptions.get(name)
                && self.written_on_return.get(name) == written_on_return.get(name)
                && self.platform_functions.get(name) == platform_functions.get(name)
        })
    }
}

/// Target platform tag from `[[quant #platform ...]]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractPlatform {
    Nt,
    Linux,
    Darwin,
    FreeBsd,
    Lp64,
    Llp64,
}

impl ContractPlatform {
    /// Every platform, in order.
    pub const ALL: [Self; 6] = [
        Self::Nt,
        Self::Linux,
        Self::Darwin,
        Self::FreeBsd,
        Self::Lp64,
        Self::Llp64,
    ];

    /// The stable spelling, identical to the serde representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nt => "nt",
            Self::Linux => "linux",
            Self::Darwin => "darwin",
            Self::FreeBsd => "free_bsd",
            Self::Lp64 => "lp64",
            Self::Llp64 => "llp64",
        }
    }
}

/// Platform scope attached to a `[[quant #platform ...]]` contract declaration.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlatformScope {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<ContractPlatform>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub negated: bool,
}

impl PlatformScope {
    #[must_use]
    pub fn is_unrestricted(&self) -> bool {
        self.platforms.is_empty()
    }

    /// This scope with its platforms sorted: two spellings of one platform
    /// set are one scope (card CONTRACT-PIN-PER-PLATFORM).
    #[must_use]
    pub fn canonical(&self) -> Self {
        let mut scope = self.clone();
        scope.platforms.sort_unstable();
        scope.platforms.dedup();
        scope
    }

    /// `default` for an unrestricted scope, else `nt`, `linux|darwin` or
    /// `not nt`.
    #[must_use]
    pub fn label(&self) -> String {
        if self.is_unrestricted() {
            return "default".to_owned();
        }
        let platforms = self
            .platforms
            .iter()
            .map(|platform| platform.as_str())
            .collect::<Vec<_>>()
            .join("|");
        if self.negated {
            format!("not {platforms}")
        } else {
            platforms
        }
    }

    /// The scope [`Self::label`] spells, platforms in any order.
    ///
    /// # Errors
    ///
    /// An unknown or repeated platform.
    pub fn parse_label(label: &str) -> Result<Self, String> {
        if label == "default" {
            return Ok(Self::default());
        }
        let (negated, platforms) = match label.strip_prefix("not ") {
            Some(rest) => (true, rest),
            None => (false, label),
        };
        let mut scope = Self {
            platforms: Vec::new(),
            negated,
        };
        for word in platforms.split('|') {
            let platform = ContractPlatform::ALL
                .into_iter()
                .find(|platform| platform.as_str() == word)
                .ok_or_else(|| format!("unknown platform `{word}` in `{label}`"))?;
            if scope.platforms.contains(&platform) {
                return Err(format!("duplicate platform `{word}` in `{label}`"));
            }
            scope.platforms.push(platform);
        }
        Ok(scope.canonical())
    }

    /// Whether this scope admits the target described by `triple`.
    #[must_use]
    pub fn matches_target_triple(&self, triple: &str) -> bool {
        if self.platforms.is_empty() {
            return true;
        }
        let lower = triple.to_ascii_lowercase();
        let is_windows = lower.contains("windows")
            || lower.contains("win32")
            || lower.contains("mingw")
            || lower.contains("msvc");
        let is_linux = lower.contains("linux");
        let is_darwin =
            lower.contains("darwin") || lower.contains("macos") || lower.contains("apple");
        let is_freebsd = lower.contains("freebsd");
        let is_64 = lower.starts_with("x86_64")
            || lower.starts_with("aarch64")
            || lower.starts_with("arm64")
            || lower.starts_with("riscv64")
            || lower.starts_with("powerpc64")
            || lower.starts_with("s390x");
        let is_llp64 = is_windows && is_64;
        let is_lp64 = !is_windows && is_64 && (is_linux || is_darwin || is_freebsd);
        let any_hit = self.platforms.iter().any(|p| match p {
            ContractPlatform::Nt => is_windows,
            ContractPlatform::Linux => is_linux,
            ContractPlatform::Darwin => is_darwin,
            ContractPlatform::FreeBsd => is_freebsd,
            ContractPlatform::Lp64 => is_lp64,
            ContractPlatform::Llp64 => is_llp64,
        });
        if self.negated { !any_hit } else { any_hit }
    }

    /// Conservative overlap check across the standard 64-bit host targets:
    /// two platform-scoped declarations overlap if any target admits both.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        const PROBES: [&str; 4] = [
            "x86_64-pc-linux-gnu",
            "x86_64-apple-darwin",
            "x86_64-unknown-freebsd",
            "x86_64-pc-windows-msvc",
        ];
        PROBES
            .iter()
            .any(|triple| self.matches_target_triple(triple) && other.matches_target_triple(triple))
    }
}

/// Card CONTRACT-PIN-PER-PLATFORM: what one declaration is known by, its
/// function and its platform scope. A function's default declaration (the
/// unrestricted scope, which sorts first) and each of its
/// `[[quant #platform ...]]` overrides are different declarations with
/// different texts, so each has its own review pin. The loader admits no two
/// declarations of one function whose scopes overlap, so the key is unique in
/// an environment; the module is no part of it, so moving a declaration to
/// another file keeps its review.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeclarationKey {
    pub function: String,
    /// Canonical ([`PlatformScope::canonical`]).
    pub scope: PlatformScope,
}

impl DeclarationKey {
    #[must_use]
    pub fn new(function: impl Into<String>, scope: &PlatformScope) -> Self {
        Self {
            function: function.into(),
            scope: scope.canonical(),
        }
    }

    /// The declaration of `function` with no platform scope.
    #[must_use]
    pub fn default_of(function: impl Into<String>) -> Self {
        Self {
            function: function.into(),
            scope: PlatformScope::default(),
        }
    }
}

/// `NAME` for a default declaration, `NAME [nt]` for a scoped one.
impl std::fmt::Display for DeclarationKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.scope.is_unrestricted() {
            formatter.write_str(&self.function)
        } else {
            write!(formatter, "{} [{}]", self.function, self.scope.label())
        }
    }
}

/// A platform-scoped contract variant stored beside the default contract table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformScopedContract {
    pub scope: PlatformScope,
    pub contract: ResourceFunctionContract,
    /// Card CONTRACT-PIN-PER-PLATFORM: the variant's own revision markers;
    /// absent for a pinned declaration that carries none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<crate::contract_revision::DeclaredRevision>,
    /// Card CONTRACT-PIN-PER-PLATFORM: why this variant is not in force. It
    /// says nothing about the default declaration or another variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withheld: Option<Box<crate::contract_revision::PinMismatch>>,
    /// Card W45-REVISION-PIN-ROUTES: whether this variant's explicit `pinned`
    /// revision marker was evaluated and matched against an audited source.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pin_evaluated: bool,
    /// Card PLATFORM-ONLY-DECLARATION-SCOPE: the return-code disposition the
    /// declaration states (`contract` is then its first class and never an
    /// entry of the function map).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relational: Option<crate::relational_post::RelationalContract>,
    /// Likewise its retention clauses (`contract` is then its custody part).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retaining: Option<crate::retained_by::RetainingContract>,
    /// Likewise the return-correlated writes it states.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub written: Vec<crate::relational_post::WrittenOnReturn>,
}

impl PlatformScopedContract {
    /// A plain custody declaration under `scope`, in force where it applies.
    #[must_use]
    pub fn plain(
        scope: PlatformScope,
        contract: ResourceFunctionContract,
        revision: Option<crate::contract_revision::DeclaredRevision>,
    ) -> Self {
        Self {
            scope,
            contract,
            revision,
            withheld: None,
            pin_evaluated: false,
            relational: None,
            retaining: None,
            written: Vec::new(),
        }
    }

    /// Whether it states custody alone, an entry of the function map.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.relational.is_none() && self.retaining.is_none()
    }

    /// The variant's effective revision mode: pinned unless its own markers
    /// make it flexible.
    #[must_use]
    pub fn mode(&self) -> crate::contract_revision::RevisionMode {
        self.revision
            .as_ref()
            .map_or(crate::contract_revision::RevisionMode::Pinned, |declared| {
                declared.mode
            })
    }
}

/// Card MEASURE-LOOKUP-RECORD-REUSE: the derived `Debug` output, field for
/// field, without the recorder slot; formatting reads the whole environment.
impl std::fmt::Debug for ResourceContracts {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.lookups.whole("debug");
        let mut formatter = formatter.debug_struct("ResourceContracts");
        formatter
            .field("functions", &self.functions)
            .field("inferred_imports", &self.inferred_imports)
            .field(
                "cross_unit_import_identities",
                &self.cross_unit_import_identities,
            );
        // Card CROSS-UNIT-OBLIGATION-CARRY: shown only when held, so every
        // other environment formats as before.
        if !self.cross_unit_import_obligations.is_empty() {
            formatter.field(
                "cross_unit_import_obligations",
                &self.cross_unit_import_obligations,
            );
        }
        // Card CROSS-UNIT-RELATIONAL-IMPORT: likewise.
        if !self.cross_unit_relational_imports.is_empty() {
            formatter.field(
                "cross_unit_relational_imports",
                &self.cross_unit_relational_imports,
            );
        }
        formatter
            .field("link_resolution_sha256", &self.link_resolution_sha256)
            .field("source_assumptions", &self.source_assumptions)
            .field("inclusion_evidence", &self.inclusion_evidence)
            .field("pending_review", &self.pending_review)
            .field("revision", &self.revision)
            .field("pin_mismatch", &self.pin_mismatch);
        if !self.evaluated_pins.is_empty() {
            formatter.field("evaluated_pins", &self.evaluated_pins);
        }
        formatter
            .field("library_version", &self.library_version)
            .field("contract_dependency", &self.contract_dependency)
            .field("refuted_by_body", &self.refuted_by_body)
            .field("held_refuted_by_body", &self.held_refuted_by_body)
            .field("relational", &self.relational)
            .field("quant_variants", &self.quant_variants)
            .field("retaining", &self.retaining)
            .field("guarded_retaining", &self.guarded_retaining)
            .field("declared_guarded", &self.declared_guarded)
            .field("inferred_lifetimes", &self.inferred_lifetimes)
            .field("lifetime_imports", &self.lifetime_imports)
            .field("cell_frames_accepted", &self.cell_frames_accepted)
            .field("superseded", &self.superseded)
            .field("contract_conflict", &self.contract_conflict)
            .field("result_ranges", &self.result_ranges)
            .field("member_effects", &self.member_effects)
            .field("keep_or_deliver", &self.keep_or_deliver);
        // Card R130-CFL-ARENA-EXT: shown only when held, so every other
        // environment formats as before.
        if !self.owned_unless.is_empty() {
            formatter.field("owned_unless", &self.owned_unless);
        }
        if !self.literal_arms.is_empty() {
            formatter.field("literal_arms", &self.literal_arms);
        }
        if !self.helper_adoptions.is_empty() {
            formatter.field("helper_adoptions", &self.helper_adoptions);
        }
        // Card OUT-PARAM-ON-RETURN-INIT: likewise.
        if !self.written_on_return.is_empty() {
            formatter.field("written_on_return", &self.written_on_return);
        }
        if !self.platform_functions.is_empty() {
            formatter.field("platform_functions", &self.platform_functions);
        }
        if let Some(target) = &self.active_target {
            formatter.field("active_target", target);
        }
        formatter.finish()
    }
}

impl ResourceContracts {
    /// The platform an environment is specialised to when its unit's target
    /// cannot be read (card PLATFORM-ONLY-DECLARATION-SCOPE): no function with
    /// a platform-scoped declaration has a contract there, its default
    /// declaration included, since nobody knows which of them applies.
    pub const UNKNOWN_TARGET: &'static str = "unknown-target";

    /// Record one platform-scoped declaration (`[[quant #platform ...]]`). It
    /// is in force nowhere until [`Self::specialize_for_target`] is given a
    /// target its scope admits.
    pub fn insert_platform_contract(
        &mut self,
        name: impl Into<String>,
        declaration: PlatformScopedContract,
    ) {
        self.platform_functions
            .entry(name.into())
            .or_default()
            .push(declaration);
    }

    /// Union a plain declaration under exactly `scope` with the recorded one
    /// of the same scope ([`ResourceFunctionContract::try_union`]).
    ///
    /// # Errors
    ///
    /// The two contracts' conflict, `self` unchanged.
    pub fn union_platform_contract(
        &mut self,
        name: &str,
        scope: &PlatformScope,
        contract: &ResourceFunctionContract,
    ) -> Result<(), ContractUnionConflict> {
        if let Some(variant) = self
            .platform_functions
            .get_mut(name)
            .into_iter()
            .flatten()
            .find(|variant| variant.scope.canonical() == scope.canonical())
        {
            variant.contract = variant.contract.try_union(contract)?;
        }
        Ok(())
    }

    /// Card CONTRACT-PIN-PER-PLATFORM: withhold the platform-scoped
    /// declaration `key` alone. The default declaration and every other
    /// variant keep their own standing.
    ///
    /// # Errors
    ///
    /// Refuses a key that names no variant in force, and a flexible variant
    /// withheld for its pin.
    pub fn withhold_platform_for_pin_mismatch(
        &mut self,
        key: &DeclarationKey,
        module: String,
        reason: crate::contract_revision::PinMismatchReason,
        lock: Option<String>,
        detail: String,
    ) -> Result<(), String> {
        let variant = self
            .platform_functions
            .get_mut(&key.function)
            .into_iter()
            .flatten()
            .find(|variant| variant.scope.canonical() == key.scope && variant.withheld.is_none())
            .ok_or_else(|| format!("`{key}` is not a platform-scoped contract in force"))?;
        if variant.mode() != crate::contract_revision::RevisionMode::Pinned
            && !reason.is_library_version()
            && !reason.is_dependency()
        {
            return Err(format!("`{key}` is flexible and has no pin to mismatch"));
        }
        variant.pin_evaluated = false;
        variant.withheld = Some(Box::new(crate::contract_revision::PinMismatch {
            module,
            contract: variant.contract.clone(),
            reason,
            lock,
            detail,
            relational: variant.relational.clone(),
            retaining: variant.retaining.clone(),
        }));
        Ok(())
    }

    /// Every platform-scoped declaration, keyed by function name.
    #[must_use]
    pub fn platform_functions(&self) -> &BTreeMap<String, Vec<PlatformScopedContract>> {
        &self.platform_functions
    }

    /// The target triple active on a target-specialized clone, if any.
    #[must_use]
    pub fn active_target(&self) -> Option<&str> {
        self.active_target.as_deref()
    }

    /// Produce a target-specialized environment for `triple`: a function with
    /// a unique matching `[[quant #platform ...]]` declaration takes that one
    /// in place of its default. Where none matches, the default stands, and a
    /// function that has none has no contract (card
    /// PLATFORM-ONLY-DECLARATION-SCOPE). Where several match, or the target
    /// is [`Self::UNKNOWN_TARGET`], the function has no contract.
    ///
    /// Card CONTRACT-PIN-PER-PLATFORM: the override brings its **own**
    /// standing and revision markers. One withheld for its pin is withheld
    /// here whatever the default's pin says, and one in force is in force here
    /// although the default is withheld. A withdrawn name
    /// ([`Self::withdraw_declaration`]) and a contract conflict have no
    /// platform-scoped declaration left, so neither is put back in force.
    ///
    /// An environment already specialised to `triple` is returned as it is.
    /// One specialised to another target no longer says which declaration was
    /// the default, so every function with a scoped one loses its contract.
    #[must_use]
    pub fn specialize_for_target(&self, triple: &str) -> Self {
        let mut copy = self.clone();
        if self.active_target.as_deref() == Some(triple) {
            return copy;
        }
        copy.active_target = Some(triple.to_owned());
        let decidable = self.active_target.is_none() && triple != Self::UNKNOWN_TARGET;
        for (name, variants) in &self.platform_functions {
            // A gateway pass gave the name another reading, or an override
            // would lend it a second one: that reading stands alone.
            if copy.has_side_reading(name) {
                continue;
            }
            let matching: Vec<&PlatformScopedContract> = variants
                .iter()
                .filter(|variant| variant.scope.matches_target_triple(triple))
                .collect();
            match matching.as_slice() {
                [only] if decidable => {
                    copy.remove_declaration(name);
                    if let Some(withheld) = &only.withheld {
                        copy.pin_mismatch
                            .insert(name.clone(), withheld.as_ref().clone());
                        // A refutation is recorded only for a name in
                        // force ([`Self::set_refuted_by_body`]).
                        copy.refuted_by_body.remove(name);
                    } else if let Some(relational) = &only.relational {
                        copy.insert_relational(name.clone(), relational.clone());
                    } else if let Some(retaining) = &only.retaining {
                        copy.insert_retaining(name.clone(), retaining.clone());
                    } else {
                        copy.functions.insert(name.clone(), only.contract.clone());
                    }
                    copy.insert_written_on_return(name.clone(), only.written.clone());
                    match &only.revision {
                        Some(revision) => {
                            copy.revision.insert(name.clone(), revision.clone());
                            if only.pin_evaluated {
                                copy.evaluated_pins.insert(name.clone());
                            } else {
                                copy.evaluated_pins.remove(name);
                            }
                        }
                        None => {
                            copy.revision.remove(name);
                            copy.evaluated_pins.remove(name);
                        }
                    }
                }
                [] if decidable => {
                    if !copy.functions.contains_key(name) {
                        copy.refuted_by_body.remove(name);
                    }
                }
                // Fail-closed: no one declaration is known to apply.
                _ => {
                    copy.remove_declaration(name);
                    copy.revision.remove(name);
                    copy.refuted_by_body.remove(name);
                }
            }
        }
        copy
    }

    /// Whether a table beside the function map gives `name` a reading.
    fn has_side_reading(&self, name: &str) -> bool {
        self.active_target.is_none()
            && (self.relational.contains_key(name)
                || self.retaining.contains_key(name)
                || self.guarded_retaining.contains_key(name)
                || self.owned_unless.contains_key(name)
                || self.literal_arms.contains_key(name)
                || self.helper_adoptions.contains_key(name)
                || self.pending_review.contains_key(name)
                || self.inferred_lifetimes.contains_key(name))
    }

    /// Take the declaration of `name` out of every table that puts one in
    /// force or records its hold; its scoped declarations stay recorded.
    fn remove_declaration(&mut self, name: &str) {
        self.functions.remove(name);
        self.pin_mismatch.remove(name);
        self.evaluated_pins.remove(name);
        self.relational.remove(name);
        self.retaining.remove(name);
        self.guarded_retaining.remove(name);
        self.declared_guarded.remove(name);
        self.literal_arms.remove(name);
        self.written_on_return.remove(name);
    }

    /// Card MEASURE-LOOKUP-RECORD-REUSE: a copy of this environment with a
    /// fresh lookup recorder, which records every read of the copy and of
    /// its clones; the copy answers every read exactly as this one does.
    #[must_use]
    pub fn with_lookup_recorder(&self) -> (Self, Arc<LookupRecorder>) {
        let recorder = LookupRecorder::new();
        let mut copy = self.clone();
        copy.lookups = RecorderSlot::holding(recorder.clone());
        (copy, recorder)
    }

    /// Card UNIT-CFG-BUILD-REUSE: whether `other` answers every read as this
    /// environment does: equal in every field but the lookup recorder. Unlike
    /// `==` this is not a consumer's read and records none, so a reuse key can
    /// be compared without changing what a lookup record says the analysis
    /// read; the caller compares the recorders with
    /// [`Self::shares_lookup_recorder`]. Both sides are destructured whole, so
    /// a new field does not compile until it is compared.
    #[must_use]
    pub fn same_declarations(&self, other: &Self) -> bool {
        let Self {
            lookups: _,
            functions,
            inferred_imports,
            cross_unit_import_identities,
            cross_unit_import_obligations,
            cross_unit_relational_imports,
            link_resolution_sha256,
            source_assumptions,
            inclusion_evidence,
            pending_review,
            revision,
            pin_mismatch,
            evaluated_pins,
            library_version,
            contract_dependency,
            refuted_by_body,
            held_refuted_by_body,
            relational,
            quant_variants,
            retaining,
            guarded_retaining,
            declared_guarded,
            inferred_lifetimes,
            lifetime_imports,
            cell_frames_accepted,
            superseded,
            contract_conflict,
            result_ranges,
            member_effects,
            keep_or_deliver,
            owned_unless,
            literal_arms,
            helper_adoptions,
            written_on_return,
            platform_functions,
            active_target,
        } = self;
        *functions == other.functions
            && *inferred_imports == other.inferred_imports
            && *cross_unit_import_identities == other.cross_unit_import_identities
            && *cross_unit_import_obligations == other.cross_unit_import_obligations
            && *cross_unit_relational_imports == other.cross_unit_relational_imports
            && *link_resolution_sha256 == other.link_resolution_sha256
            && *source_assumptions == other.source_assumptions
            && *inclusion_evidence == other.inclusion_evidence
            && *pending_review == other.pending_review
            && *revision == other.revision
            && *pin_mismatch == other.pin_mismatch
            && *evaluated_pins == other.evaluated_pins
            && *library_version == other.library_version
            && *contract_dependency == other.contract_dependency
            && *refuted_by_body == other.refuted_by_body
            && *held_refuted_by_body == other.held_refuted_by_body
            && *relational == other.relational
            && *quant_variants == other.quant_variants
            && *retaining == other.retaining
            && *guarded_retaining == other.guarded_retaining
            && *declared_guarded == other.declared_guarded
            && *inferred_lifetimes == other.inferred_lifetimes
            && *lifetime_imports == other.lifetime_imports
            && *cell_frames_accepted == other.cell_frames_accepted
            && *superseded == other.superseded
            && *contract_conflict == other.contract_conflict
            && *result_ranges == other.result_ranges
            && *member_effects == other.member_effects
            && *keep_or_deliver == other.keep_or_deliver
            && *owned_unless == other.owned_unless
            && *literal_arms == other.literal_arms
            && *helper_adoptions == other.helper_adoptions
            && *written_on_return == other.written_on_return
            && *platform_functions == other.platform_functions
            && *active_target == other.active_target
    }

    /// Card UNIT-CFG-BUILD-REUSE: whether a read of `other` is recorded where
    /// a read of this environment is: the same recorder, or none for both.
    #[must_use]
    pub fn shares_lookup_recorder(&self, other: &Self) -> bool {
        self.lookups.same_recorder(&other.lookups)
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: replay a per-build lookup log into
    /// this environment's attached recorder (no-op when none is attached).
    pub fn record_lookup_log(&self, log: &crate::contract_lookup_record::LookupLog) {
        self.lookups.merge(log);
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: raw `source_assumptions` for reuse
    /// key comparison. Not a consumer read: records nothing.
    #[must_use]
    pub fn raw_source_assumptions(&self) -> &BTreeMap<String, String> {
        &self.source_assumptions
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: non-consulting named membership check
    /// in `functions`, recording only the lookup for `name`.
    #[must_use]
    pub fn has_function(&self, name: &str) -> bool {
        let found = self.functions.contains_key(name);
        self.lookups.name(name, found);
        found
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: non-consulting named lookup in
    /// `functions`, recording only the lookup for `name`.
    #[must_use]
    pub fn function_entry(&self, name: &str) -> Option<&ResourceFunctionContract> {
        let found = self.functions.get(name);
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: non-consulting named lookup matching
    /// [`Self::contract`] without recording a rule-13f consultation note.
    #[must_use]
    pub fn contract_entry(&self, name: &str) -> Option<&ResourceFunctionContract> {
        let found = if self.has_guarded_interface(name) {
            None
        } else {
            self.functions
                .get(name)
                .or_else(|| self.inferred_imports.get(name))
        };
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: non-consulting named membership check
    /// in `relational`, recording only the lookup for `name`.
    #[must_use]
    pub fn has_relational(&self, name: &str) -> bool {
        let found = self.relational.contains_key(name);
        self.lookups.name(name, found);
        found
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: non-consulting named lookup in
    /// `relational`, recording only the lookup for `name`.
    #[must_use]
    pub fn relational_entry(
        &self,
        name: &str,
    ) -> Option<&crate::relational_post::RelationalContract> {
        let found = self.relational.get(name);
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: non-consulting named lookup in
    /// `quant_variants`, recording only the lookup for `name`.
    #[must_use]
    pub fn quant_variant_entry(
        &self,
        name: &str,
    ) -> Option<&crate::quant_variant_contract::QuantVariantContract> {
        let found = self.quant_variants.get(name);
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: non-consulting named lookup in
    /// `retaining`, recording only the lookup for `name`.
    #[must_use]
    pub fn retaining_entry(&self, name: &str) -> Option<&crate::retained_by::RetainingContract> {
        let found = self.retaining.get(name);
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: non-consulting named lookup in
    /// `guarded_retaining`, recording only the lookup for `name`.
    #[must_use]
    pub fn guarded_retaining_entry(
        &self,
        name: &str,
    ) -> Option<&crate::retained_by::RetainingContract> {
        let found = self.guarded_retaining.get(name);
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card UNIT-FINAL-ROWS-REBUILD-CFG: snapshot this environment restricted
    /// to what `log` actually read (named hits & misses, scalars, and any
    /// per-table whole-map reads that can be checked without comparing the
    /// whole `functions` table). Returns `None` fail-closed when `log`
    /// contains an unrestricted whole-map read (such as `functions`, `eq`,
    /// `serialize`, `debug`, etc.).
    ///
    /// Also returns whether `source_assumptions` was read so the caller can
    /// intern and compare `source_assumptions` once per pass rather than
    /// cloning contract texts per entry. Not a consumer read: records nothing.
    #[must_use]
    pub fn restrict(
        &self,
        log: &crate::contract_lookup_record::LookupLog,
    ) -> Option<(RestrictedEnvironment, bool)> {
        let mut read_source_assumptions = false;
        let mut read_relational = false;
        let mut read_quant_variants = false;
        let mut read_retaining = false;
        let mut read_guarded_retaining = false;
        let mut read_lifetime_summaries = false;
        let mut read_member_effects = false;
        let mut read_keep_or_deliver = false;
        let mut read_owned_unless = false;
        let mut read_literal_arms = false;
        let mut read_helper_adoptions = false;
        for accessor in &log.whole_map_reads {
            match accessor.as_str() {
                "source_assumptions" => read_source_assumptions = true,
                "relational" => read_relational = true,
                "quant_variants" => read_quant_variants = true,
                "retaining" => read_retaining = true,
                "guarded_retaining" => read_guarded_retaining = true,
                "lifetime_declarations" | "cell_protocols" => {
                    read_retaining = true;
                    read_guarded_retaining = true;
                }
                "lifetime_summaries" => read_lifetime_summaries = true,
                "member_effects" => read_member_effects = true,
                "keep_or_deliver" => read_keep_or_deliver = true,
                "owned_unless" => read_owned_unless = true,
                "literal_arms" => read_literal_arms = true,
                "helper_adoptions" => read_helper_adoptions = true,
                _ => return None,
            }
        }
        // Destructure every field so adding a new field to `ResourceContracts`
        // fails to compile until `RestrictedEnvironment` accounts for it.
        let Self {
            lookups,
            functions,
            inferred_imports,
            cross_unit_import_identities,
            cross_unit_import_obligations,
            cross_unit_relational_imports,
            link_resolution_sha256,
            source_assumptions: _,
            inclusion_evidence: _,
            pending_review,
            revision,
            pin_mismatch,
            evaluated_pins,
            library_version,
            contract_dependency,
            refuted_by_body,
            held_refuted_by_body,
            relational,
            quant_variants,
            retaining,
            guarded_retaining,
            declared_guarded,
            inferred_lifetimes,
            lifetime_imports,
            cell_frames_accepted,
            superseded,
            contract_conflict,
            result_ranges,
            member_effects,
            keep_or_deliver,
            owned_unless,
            literal_arms,
            helper_adoptions,
            written_on_return,
            platform_functions,
            active_target,
        } = self;

        fn pick<V: Clone>(
            map: &BTreeMap<String, V>,
            names: &BTreeSet<String>,
        ) -> BTreeMap<String, V> {
            names
                .iter()
                .filter_map(|name| map.get(name).map(|value| (name.clone(), value.clone())))
                .collect()
        }

        let names = log.names();
        let snapshot = RestrictedEnvironment {
            lookups: lookups.clone(),
            functions: pick(functions, &names),
            inferred_imports: pick(inferred_imports, &names),
            cross_unit_import_identities: pick(cross_unit_import_identities, &names),
            cross_unit_import_obligations: pick(cross_unit_import_obligations, &names),
            cross_unit_relational_imports: pick(cross_unit_relational_imports, &names),
            link_resolution_sha256: link_resolution_sha256.clone(),
            pending_review: pick(pending_review, &names),
            revision: pick(revision, &names),
            pin_mismatch: pick(pin_mismatch, &names),
            evaluated_pins: names
                .iter()
                .filter(|name| evaluated_pins.contains(*name))
                .cloned()
                .collect(),
            library_version: pick(library_version, &names),
            contract_dependency: pick(contract_dependency, &names),
            refuted_by_body: pick(refuted_by_body, &names),
            held_refuted_by_body: pick(held_refuted_by_body, &names),
            relational: pick(relational, &names),
            quant_variants: pick(quant_variants, &names),
            retaining: pick(retaining, &names),
            guarded_retaining: pick(guarded_retaining, &names),
            declared_guarded: names
                .iter()
                .filter(|name| declared_guarded.contains(*name))
                .cloned()
                .collect(),
            inferred_lifetimes: pick(inferred_lifetimes, &names),
            lifetime_imports: pick(lifetime_imports, &names),
            cell_frames_accepted: *cell_frames_accepted,
            superseded: pick(superseded, &names),
            contract_conflict: pick(contract_conflict, &names),
            result_ranges: pick(result_ranges, &names),
            member_effects: pick(member_effects, &names),
            keep_or_deliver: pick(keep_or_deliver, &names),
            owned_unless: pick(owned_unless, &names),
            literal_arms: pick(literal_arms, &names),
            helper_adoptions: pick(helper_adoptions, &names),
            written_on_return: pick(written_on_return, &names),
            platform_functions: pick(platform_functions, &names),
            active_target: active_target.clone(),
            whole_relational: read_relational.then(|| relational.clone()),
            whole_quant_variants: read_quant_variants.then(|| quant_variants.clone()),
            whole_retaining: read_retaining.then(|| retaining.clone()),
            whole_guarded_retaining: read_guarded_retaining.then(|| guarded_retaining.clone()),
            whole_inferred_lifetimes: read_lifetime_summaries.then(|| inferred_lifetimes.clone()),
            whole_lifetime_imports: read_lifetime_summaries.then(|| lifetime_imports.clone()),
            whole_member_effects: read_member_effects.then(|| member_effects.clone()),
            whole_keep_or_deliver: read_keep_or_deliver.then(|| keep_or_deliver.clone()),
            whole_owned_unless: read_owned_unless.then(|| owned_unless.clone()),
            whole_literal_arms: read_literal_arms.then(|| literal_arms.clone()),
            whole_helper_adoptions: read_helper_adoptions.then(|| helper_adoptions.clone()),
            names,
        };
        Some((snapshot, read_source_assumptions))
    }

    /// Card MEASURE-LOOKUP-RECORD-REUSE: SHA-256 of this environment
    /// restricted to `names`: for each name, its entry in every name-keyed
    /// table (or `null`), and the environment's scalars (the link-resolution
    /// digest and the callee-frame acceptance). Contract texts
    /// (`source_assumptions`) and inclusion provenance are keyed by module and
    /// reachable only through whole-map accessors, so a consumer that read
    /// them recorded a whole-map read; the entries here are the elaborated
    /// ones, so an included or inherited parent's change moves the entry of
    /// every name that inherits it. Not a read: nothing is recorded.
    ///
    /// # Errors
    ///
    /// An entry that does not serialize.
    pub fn restricted_sha256(&self, names: &BTreeSet<String>) -> Result<String, String> {
        // Destructure every field so any new table or scalar added to
        // `ResourceContracts` must be explicitly accounted for here.
        let Self {
            lookups: _,
            functions,
            inferred_imports,
            cross_unit_import_identities,
            cross_unit_import_obligations,
            cross_unit_relational_imports,
            link_resolution_sha256,
            source_assumptions: _,
            inclusion_evidence: _,
            pending_review,
            revision,
            pin_mismatch,
            evaluated_pins,
            library_version,
            contract_dependency,
            refuted_by_body,
            held_refuted_by_body,
            relational,
            quant_variants,
            retaining,
            guarded_retaining,
            declared_guarded,
            inferred_lifetimes,
            lifetime_imports,
            cell_frames_accepted,
            superseded,
            contract_conflict,
            result_ranges,
            member_effects,
            keep_or_deliver,
            owned_unless,
            literal_arms,
            helper_adoptions,
            written_on_return,
            platform_functions,
            active_target,
        } = self;

        fn entry<V: Serialize>(
            map: &BTreeMap<String, V>,
            name: &str,
        ) -> Result<serde_json::Value, String> {
            map.get(name)
                .map(serde_json::to_value)
                .transpose()
                .map(|value| value.unwrap_or(serde_json::Value::Null))
                .map_err(|error| error.to_string())
        }
        let mut entries = serde_json::Map::new();
        for name in names {
            let mut tables = serde_json::json!({
                "functions": entry(functions, name)?,
                "inferred_imports": entry(inferred_imports, name)?,
                "cross_unit_import_identities": entry(cross_unit_import_identities, name)?,
                "pending_review": entry(pending_review, name)?,
                "revision": entry(revision, name)?,
                "pin_mismatch": entry(pin_mismatch, name)?,
                "library_version": entry(library_version, name)?,
                "refuted_by_body": entry(refuted_by_body, name)?,
                "relational": entry(relational, name)?,
                "retaining": entry(retaining, name)?,
                "guarded_retaining": entry(guarded_retaining, name)?,
                "declared_guarded": declared_guarded.contains(name),
                "inferred_lifetimes": entry(inferred_lifetimes, name)?,
                "lifetime_imports": entry(lifetime_imports, name)?,
                "superseded": entry(superseded, name)?,
                "contract_conflict": entry(contract_conflict, name)?,
                "result_ranges": entry(result_ranges, name)?,
                "member_effects": entry(member_effects, name)?,
                "keep_or_deliver": entry(keep_or_deliver, name)?,
            });
            // Inline `quant variant { ... };` contracts (§C04.13.2a): a name
            // with a variant contract adds its entry; every other name hashes
            // exactly as before.
            if let Some(variant) = quant_variants.get(name) {
                tables["quant_variants"] =
                    serde_json::to_value(variant).map_err(|error| error.to_string())?;
            }
            if let Some(held_refutations) = held_refuted_by_body.get(name) {
                tables["held_refuted_by_body"] =
                    serde_json::to_value(held_refutations).map_err(|error| error.to_string())?;
            }
            // Card R130-CFL-ARENA-EXT: likewise an owned-unless declaration.
            if let Some(declaration) = owned_unless.get(name) {
                tables["owned_unless"] =
                    serde_json::to_value(declaration).map_err(|error| error.to_string())?;
            }
            // Card ONIGMO-REGION-FREE-ARRAYS-ARM: likewise multi-arm literal declarations.
            if let Some(arms) = literal_arms.get(name) {
                tables["literal_arms"] =
                    serde_json::to_value(arms).map_err(|error| error.to_string())?;
            }
            // Card CUSTODY-BREAKAGE-HELPER-ADOPTION: likewise a derived
            // adoption summary.
            if let Some(adoption) = helper_adoptions.get(name) {
                tables["helper_adoptions"] =
                    serde_json::to_value(adoption).map_err(|error| error.to_string())?;
            }
            // Card OUT-PARAM-ON-RETURN-INIT: likewise a return-correlated
            // write.
            if let Some(written) = written_on_return.get(name) {
                tables["written_on_return"] =
                    serde_json::to_value(written).map_err(|error| error.to_string())?;
            }
            if evaluated_pins.contains(name) {
                tables["evaluated_pins"] = serde_json::Value::Bool(true);
            }
            // Card QUIRIN-AUDIT-CONNECT: a name with declared dependencies
            // adds its entry; every other name hashes exactly as before.
            if let Some(dependencies) = contract_dependency.get(name) {
                tables["contract_dependency"] =
                    serde_json::to_value(dependencies).map_err(|error| error.to_string())?;
            }
            // Card CROSS-UNIT-OBLIGATION-CARRY: likewise an import's residual
            // obligations.
            if let Some(obligations) = cross_unit_import_obligations.get(name) {
                tables["cross_unit_import_obligations"] =
                    serde_json::to_value(obligations).map_err(|error| error.to_string())?;
            }
            // Card CROSS-UNIT-RELATIONAL-IMPORT: likewise an imported
            // relational disposition.
            if let Some(import) = cross_unit_relational_imports.get(name) {
                tables["cross_unit_relational_imports"] =
                    serde_json::to_value(import).map_err(|error| error.to_string())?;
            }
            // Likewise a `[[quant #platform ...]]` override: the analyzer reads
            // it in place of the default entry under its target.
            if let Some(overrides) = platform_functions.get(name) {
                tables["platform_functions"] =
                    serde_json::to_value(overrides).map_err(|error| error.to_string())?;
            }
            entries.insert(name.clone(), tables);
        }
        let mut scalars = serde_json::json!({
            "link_resolution_sha256": link_resolution_sha256,
            "cell_frames_accepted": cell_frames_accepted,
        });
        if let Some(target) = active_target {
            scalars["active_target"] = serde_json::Value::String(target.clone());
        }
        let value = serde_json::json!({
            "schema": "quirin-restricted-environment/1",
            "scalars": scalars,
            "names": entries,
        });
        serde_json::to_vec(&value)
            .map(|bytes| crate::sha256_hex(&bytes))
            .map_err(|error| error.to_string())
    }

    /// Card MEASURE-LOOKUP-RECORD-REUSE: whether any name-keyed table holds
    /// `name` (the check of a recorded `found`). Not a read.
    #[must_use]
    pub fn holds_name(&self, name: &str) -> bool {
        let Self {
            lookups: _,
            functions,
            inferred_imports,
            cross_unit_import_identities,
            cross_unit_import_obligations,
            cross_unit_relational_imports,
            link_resolution_sha256: _,
            source_assumptions: _,
            inclusion_evidence: _,
            pending_review,
            revision,
            pin_mismatch,
            evaluated_pins,
            library_version,
            contract_dependency,
            refuted_by_body,
            held_refuted_by_body,
            relational,
            quant_variants,
            retaining,
            guarded_retaining,
            declared_guarded,
            inferred_lifetimes,
            lifetime_imports,
            cell_frames_accepted: _,
            superseded,
            contract_conflict,
            result_ranges,
            member_effects,
            keep_or_deliver,
            owned_unless,
            literal_arms,
            helper_adoptions,
            written_on_return,
            platform_functions,
            active_target: _,
        } = self;
        functions.contains_key(name)
            || inferred_imports.contains_key(name)
            || cross_unit_import_identities.contains_key(name)
            || cross_unit_import_obligations.contains_key(name)
            || cross_unit_relational_imports.contains_key(name)
            || pending_review.contains_key(name)
            || revision.contains_key(name)
            || pin_mismatch.contains_key(name)
            || evaluated_pins.contains(name)
            || library_version.contains_key(name)
            || contract_dependency.contains_key(name)
            || refuted_by_body.contains_key(name)
            || held_refuted_by_body.contains_key(name)
            || relational.contains_key(name)
            || quant_variants.contains_key(name)
            || retaining.contains_key(name)
            || guarded_retaining.contains_key(name)
            || declared_guarded.contains(name)
            || inferred_lifetimes.contains_key(name)
            || lifetime_imports.contains_key(name)
            || superseded.contains_key(name)
            || contract_conflict.contains_key(name)
            || result_ranges.contains_key(name)
            || member_effects.contains_key(name)
            || keep_or_deliver.contains_key(name)
            || owned_unless.contains_key(name)
            || literal_arms.contains_key(name)
            || helper_adoptions.contains_key(name)
            || written_on_return.contains_key(name)
            || platform_functions.contains_key(name)
    }

    #[must_use]
    pub fn new(contracts: impl IntoIterator<Item = (impl Into<String>, ResourceApiKind)>) -> Self {
        Self {
            lookups: RecorderSlot::default(),
            functions: contracts
                .into_iter()
                .map(|(name, kind)| (name.into(), ResourceFunctionContract::from(kind)))
                .collect(),
            inferred_imports: BTreeMap::new(),
            cross_unit_import_identities: BTreeMap::new(),
            cross_unit_import_obligations: BTreeMap::new(),
            cross_unit_relational_imports: BTreeMap::new(),
            link_resolution_sha256: None,
            source_assumptions: BTreeMap::new(),
            inclusion_evidence: BTreeMap::new(),
            pending_review: BTreeMap::new(),
            revision: BTreeMap::new(),
            pin_mismatch: BTreeMap::new(),
            evaluated_pins: BTreeSet::new(),
            library_version: BTreeMap::new(),
            contract_dependency: BTreeMap::new(),
            refuted_by_body: BTreeMap::new(),
            held_refuted_by_body: BTreeMap::new(),
            relational: BTreeMap::new(),
            quant_variants: BTreeMap::new(),
            retaining: BTreeMap::new(),
            guarded_retaining: BTreeMap::new(),
            declared_guarded: BTreeSet::new(),
            inferred_lifetimes: BTreeMap::new(),
            lifetime_imports: BTreeMap::new(),
            cell_frames_accepted: false,
            superseded: BTreeMap::new(),
            contract_conflict: BTreeMap::new(),
            result_ranges: BTreeMap::new(),
            member_effects: BTreeMap::new(),
            keep_or_deliver: BTreeMap::new(),
            owned_unless: BTreeMap::new(),
            literal_arms: BTreeMap::new(),
            helper_adoptions: BTreeMap::new(),
            written_on_return: BTreeMap::new(),
            platform_functions: BTreeMap::new(),
            active_target: None,
        }
    }

    /// Card MEMBER-EFFECT-SUMMARY (rule 38j): `name`'s validated contract
    /// with its member effect, if it has one.
    #[must_use]
    pub fn member_effect(&self, name: &str) -> Option<&crate::member_effect::MemberEffectSummary> {
        let found = self.member_effects.get(name);
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card MEMBER-EFFECT-SUMMARY: every member-effect summary in force.
    #[must_use]
    pub fn member_effects(&self) -> &BTreeMap<String, crate::member_effect::MemberEffectSummary> {
        self.lookups.whole("member_effects");
        &self.member_effects
    }

    /// Card MEMBER-EFFECT-SUMMARY: install `name`'s member-effect summary. A
    /// name the ordinary table or a guarded interface already holds keeps
    /// that entry and gets none: a declaration is never replaced by an
    /// inference.
    pub fn insert_member_effect(
        &mut self,
        name: impl Into<String>,
        summary: crate::member_effect::MemberEffectSummary,
    ) {
        let name = name.into();
        self.lookups.name(&name, self.functions.contains_key(&name));
        if self.functions.contains_key(&name) || self.has_guarded_interface(&name) {
            return;
        }
        self.member_effects.insert(name, summary);
    }

    /// Card OUT-SLOT-CONDITIONAL-DELIVERY (rule 85): `name`'s validated
    /// keep-or-deliver summary, if it has one.
    #[must_use]
    pub fn keep_or_deliver(
        &self,
        name: &str,
    ) -> Option<&crate::keep_or_deliver::KeepOrDeliverSummary> {
        let found = self.keep_or_deliver.get(name);
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card OUT-SLOT-CONDITIONAL-DELIVERY: every keep-or-deliver summary in
    /// force.
    #[must_use]
    pub fn keep_or_deliver_summaries(
        &self,
    ) -> &BTreeMap<String, crate::keep_or_deliver::KeepOrDeliverSummary> {
        self.lookups.whole("keep_or_deliver");
        &self.keep_or_deliver
    }

    /// Card OUT-SLOT-CONDITIONAL-DELIVERY: install `name`'s keep-or-deliver
    /// summary. A name the ordinary table or a guarded interface already
    /// holds keeps that entry and gets none: a declaration is never replaced
    /// by an inference.
    pub fn insert_keep_or_deliver(
        &mut self,
        name: impl Into<String>,
        summary: crate::keep_or_deliver::KeepOrDeliverSummary,
    ) {
        let name = name.into();
        self.lookups.name(&name, self.functions.contains_key(&name));
        if self.functions.contains_key(&name) || self.has_guarded_interface(&name) {
            return;
        }
        self.keep_or_deliver.insert(name, summary);
    }

    /// Card **R130-CFL-ARENA-EXT** (§C04.3.7, rule 111): `name`'s
    /// `resource_return_owned_unless` declaration, if it has one.
    #[must_use]
    pub fn owned_unless(&self, name: &str) -> Option<&crate::owned_unless::OwnedUnlessContract> {
        let found = self.owned_unless.get(name);
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card R130-CFL-ARENA-EXT: every owned-unless declaration in force.
    #[must_use]
    pub fn owned_unless_declarations(
        &self,
    ) -> &BTreeMap<String, crate::owned_unless::OwnedUnlessContract> {
        self.lookups.whole("owned_unless");
        &self.owned_unless
    }

    /// Card **ONIGMO-REGION-FREE-ARRAYS-ARM** (§C04.5): `name`'s multi-arm
    /// literal-argument declarations, if it has any.
    #[must_use]
    pub fn literal_arms_for(&self, name: &str) -> Option<&[LiteralArmContract]> {
        let found = self.literal_arms.get(name);
        self.lookups.name(name, found.is_some());
        found.map(Vec::as_slice)
    }

    /// Card **ONIGMO-REGION-FREE-ARRAYS-ARM** (§C04.5): every multi-arm
    /// literal-argument declaration in force.
    #[must_use]
    pub fn literal_arms(&self) -> &BTreeMap<String, Vec<LiteralArmContract>> {
        self.lookups.whole("literal_arms");
        &self.literal_arms
    }

    /// Card **ONIGMO-REGION-FREE-ARRAYS-ARM** (§C04.5): install `name`'s
    /// pairwise-disjoint literal-argument arms. The name leaves `functions`:
    /// unaware consumers fail closed (seeing an uncontracted callee).
    pub fn insert_literal_arms(&mut self, name: impl Into<String>, arms: Vec<LiteralArmContract>) {
        let name = name.into();
        self.lookups.name(&name, self.functions.contains_key(&name));
        self.functions.remove(&name);
        self.literal_arms.insert(name, arms);
    }

    /// Card **CUSTODY-BREAKAGE-HELPER-ADOPTION**: `name`'s derived helper
    /// adoption summary, if it has one. Never in [`Self::functions`].
    #[must_use]
    pub fn helper_adoption(
        &self,
        name: &str,
    ) -> Option<&crate::helper_adoption::HelperAdoptionContract> {
        let found = self.helper_adoptions.get(name);
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card CUSTODY-BREAKAGE-HELPER-ADOPTION: every derived helper adoption
    /// summary in force.
    #[must_use]
    pub fn helper_adoption_declarations(
        &self,
    ) -> &BTreeMap<String, crate::helper_adoption::HelperAdoptionContract> {
        self.lookups.whole("helper_adoptions");
        &self.helper_adoptions
    }

    /// Card CUSTODY-BREAKAGE-HELPER-ADOPTION: install `name`'s derived helper
    /// adoption summary. A name the ordinary table or a guarded interface
    /// already holds keeps that entry and gets none; otherwise the name is
    /// withheld from `functions` and installed only here.
    pub fn insert_helper_adoption(
        &mut self,
        name: impl Into<String>,
        summary: crate::helper_adoption::HelperAdoptionContract,
    ) {
        let name = name.into();
        self.lookups.name(&name, self.functions.contains_key(&name));
        if self.functions.contains_key(&name) || self.has_guarded_interface(&name) {
            return;
        }
        self.helper_adoptions.insert(name, summary);
    }

    /// Card **OUT-PARAM-ON-RETURN-INIT** (§C04.13.3, gateway rule 123): the
    /// return-correlated writes `name`'s declaration states, if any.
    #[must_use]
    pub fn written_on_return(
        &self,
        name: &str,
    ) -> Option<&[crate::relational_post::WrittenOnReturn]> {
        let found = self.written_on_return.get(name);
        self.lookups.name(name, found.is_some());
        found.map(Vec::as_slice)
    }

    /// Card OUT-PARAM-ON-RETURN-INIT (rule 123): `name`'s return-correlated
    /// writes while its declaration stands at `arity` arguments: a function
    /// map entry, an unwithdrawn relational disposition or a retaining
    /// declaration of that arity. A declaration a pin mismatch, conflict or
    /// withdrawal removed states nothing here.
    #[must_use]
    pub fn standing_written_on_return(
        &self,
        name: &str,
        arity: usize,
    ) -> Option<&[crate::relational_post::WrittenOnReturn]> {
        let written = self.written_on_return.get(name);
        self.lookups.name(name, written.is_some());
        let written = written?;
        let stands = if let Some(relational) = self.relational.get(name) {
            relational.withdrawn.is_none()
                && relational
                    .classes
                    .iter()
                    .all(|class| class.contract.parameters.len() == arity)
        } else {
            self.functions
                .get(name)
                .or_else(|| self.retaining.get(name).map(|r| &r.contract))
                .or_else(|| self.guarded_retaining.get(name).map(|r| &r.contract))
                .is_some_and(|contract| contract.parameters.len() == arity)
        };
        stands.then_some(written.as_slice())
    }

    /// Card OUT-PARAM-ON-RETURN-INIT: every return-correlated write in force.
    #[must_use]
    pub fn written_on_return_table(
        &self,
    ) -> &BTreeMap<String, Vec<crate::relational_post::WrittenOnReturn>> {
        self.lookups.whole("written_on_return");
        &self.written_on_return
    }

    /// Card OUT-PARAM-ON-RETURN-INIT: install `name`'s return-correlated
    /// writes beside its custody entry. Only the loader calls this.
    pub fn insert_written_on_return(
        &mut self,
        name: impl Into<String>,
        written: Vec<crate::relational_post::WrittenOnReturn>,
    ) {
        if !written.is_empty() {
            self.written_on_return.insert(name.into(), written);
        }
    }

    /// Card R130-CFL-ARENA-EXT: install `name`'s owned-unless declaration.
    /// The name leaves the function map: one name has one reading. Only the
    /// loader calls this; no inference produces one.
    pub fn insert_owned_unless(
        &mut self,
        name: impl Into<String>,
        declaration: crate::owned_unless::OwnedUnlessContract,
    ) {
        let name = name.into();
        self.lookups.name(&name, self.functions.contains_key(&name));
        self.functions.remove(&name);
        self.owned_unless.insert(name, declaration);
    }

    /// Card CELL-GUARD-RESULT-RANGE-CHECKED (rule 38e): the pin-derived result
    /// sets the route installed, with their standing.
    #[must_use]
    pub fn result_ranges(&self) -> &BTreeMap<String, crate::result_range::ResultRangeFact> {
        self.lookups.whole("result_ranges");
        &self.result_ranges
    }

    /// Card CELL-GUARD-RESULT-RANGE-CHECKED: `name`'s result set while it is
    /// in force; `None` for one held, withdrawn, unchecked or absent.
    #[must_use]
    pub fn result_range_in_force(
        &self,
        name: &str,
    ) -> Option<&crate::result_range::ResultRangeFact> {
        let found = self.result_ranges.get(name);
        self.lookups.name(name, found.is_some());
        found.filter(|fact| fact.standing == crate::result_range::ResultRangeStanding::InForce)
    }

    /// Card CELL-GUARD-RESULT-RANGE-CHECKED: install the route's result sets.
    pub fn set_result_ranges(
        &mut self,
        ranges: BTreeMap<String, crate::result_range::ResultRangeFact>,
    ) {
        self.result_ranges = ranges;
    }

    /// Card CONTRACT-SUPERSESSION (contract spec §C06.6): the declarations
    /// retained as superseded, per function.
    #[must_use]
    pub fn superseded(
        &self,
    ) -> &BTreeMap<String, Vec<crate::contract_supersession::SupersededDeclaration>> {
        self.lookups.whole("superseded");
        &self.superseded
    }

    /// Card CONTRACT-SUPERSESSION: the functions withheld because their
    /// declarations' stamps do not decide between them.
    #[must_use]
    pub fn contract_conflict(
        &self,
    ) -> &BTreeMap<String, crate::contract_supersession::ContractConflict> {
        self.lookups.whole("contract_conflict");
        &self.contract_conflict
    }

    /// Declares the environment's supersession record. The contract loader
    /// sets it from the source transform and rechecks it (a withheld
    /// function is in no table).
    pub fn set_supersession(
        &mut self,
        superseded: BTreeMap<String, Vec<crate::contract_supersession::SupersededDeclaration>>,
        conflicts: BTreeMap<String, crate::contract_supersession::ContractConflict>,
    ) {
        self.superseded = superseded;
        self.contract_conflict = conflicts;
    }

    pub fn insert(&mut self, name: impl Into<String>, kind: ResourceApiKind) {
        self.insert_contract(name, ResourceFunctionContract::from(kind));
    }

    pub fn insert_contract(&mut self, name: impl Into<String>, contract: ResourceFunctionContract) {
        let name = name.into();
        self.lookups.name(&name, self.functions.contains_key(&name));
        // An ordinary overlay has no representation of guarded entry
        // obligations. Withdrawal must be explicit before replacing one.
        if !self.has_guarded_interface(&name) {
            self.functions.insert(name, contract);
        }
    }

    /// Integrate `contract` under `name` by unioning with any existing plain
    /// custody contract for `name` via [`ResourceFunctionContract::try_union`].
    ///
    /// Fails closed with [`ContractUnionConflict`] (leaving `self` unchanged)
    /// whenever the existing and incoming contracts disagree on primary custody
    /// or contradict on any orthogonal facet.
    pub fn union_contract(
        &mut self,
        name: impl Into<String>,
        contract: ResourceFunctionContract,
    ) -> Result<(), ContractUnionConflict> {
        let name = name.into();
        self.lookups.name(&name, self.functions.contains_key(&name));
        if self.has_guarded_interface(&name) {
            return Ok(());
        }
        if let Some(existing) = self.functions.get(&name) {
            let merged = existing.try_union(&contract)?;
            self.functions.insert(name, merged);
        } else {
            self.functions.insert(name, contract);
        }
        Ok(())
    }

    /// Atomically union all plain custody contracts from `other` into `self`.
    ///
    /// If any function name conflicts, `self` is left completely unmodified
    /// and the conflicting `(function_name, conflict)` is returned.
    ///
    /// Card PLATFORM-ONLY-DECLARATION-SCOPE: the result states no target, so a
    /// name either side has a platform-scoped declaration of is carried as its
    /// scoped declarations and as nothing else: no entry of the function map,
    /// not even a default one, stands for every target.
    pub fn union_functions_from(
        &mut self,
        other: &Self,
    ) -> Result<(), (String, ContractUnionConflict)> {
        let mut staged = Vec::with_capacity(other.functions.len());
        for (name, incoming) in &other.functions {
            if self.has_guarded_interface(name)
                || self.platform_functions.contains_key(name)
                || other.platform_functions.contains_key(name)
            {
                continue;
            }
            let merged = if let Some(existing) = self.functions.get(name) {
                existing
                    .try_union(incoming)
                    .map_err(|conflict| (name.clone(), conflict))?
            } else {
                incoming.clone()
            };
            staged.push((name.clone(), merged));
        }
        for (name, merged) in staged {
            self.functions.insert(name, merged);
        }
        for (name, variants) in &other.platform_functions {
            self.functions.remove(name);
            let known = self.platform_functions.entry(name.clone()).or_default();
            for variant in variants {
                if !known.contains(variant) {
                    known.push(variant.clone());
                }
            }
        }
        Ok(())
    }

    /// Install the contracts of independently replayable cross-unit imports.
    /// The gateway certificate checker refuses a nonempty import map without
    /// matching home evidence; this setter conveys no authority by itself.
    pub fn set_lifetime_imports(
        &mut self,
        imports: BTreeMap<String, crate::loop_lifetime::InferredLifetimeSummary>,
    ) {
        self.lifetime_imports = imports;
    }
    #[must_use]
    pub fn lifetime_imports(
        &self,
    ) -> &BTreeMap<String, crate::loop_lifetime::InferredLifetimeSummary> {
        self.lookups.whole("lifetime_imports");
        &self.lifetime_imports
    }
    #[must_use]
    pub fn lifetime_summary(
        &self,
        name: &str,
    ) -> Option<&crate::loop_lifetime::InferredLifetimeSummary> {
        let found = self
            .inferred_lifetimes
            .get(name)
            .or_else(|| self.lifetime_imports.get(name));
        self.lookups.name(name, found.is_some());
        found
    }
    pub fn lifetime_summaries(
        &self,
    ) -> impl Iterator<Item = (&String, &crate::loop_lifetime::InferredLifetimeSummary)> {
        self.lookups.whole("lifetime_summaries");
        self.inferred_lifetimes.iter().chain(&self.lifetime_imports)
    }

    pub fn set_inferred_imports(&mut self, imports: BTreeMap<String, ResourceFunctionContract>) {
        self.inferred_imports = imports;
    }

    #[must_use]
    pub fn inferred_imports(&self) -> &BTreeMap<String, ResourceFunctionContract> {
        self.lookups.whole("inferred_imports");
        &self.inferred_imports
    }

    pub fn set_cross_unit_import_identities(
        &mut self,
        identities: BTreeMap<String, CrossUnitImportIdentity>,
    ) {
        self.cross_unit_import_identities = identities;
    }

    #[must_use]
    pub fn cross_unit_import_identities(&self) -> &BTreeMap<String, CrossUnitImportIdentity> {
        self.lookups.whole("cross_unit_import_identities");
        &self.cross_unit_import_identities
    }

    /// Card **CROSS-UNIT-OBLIGATION-CARRY** (rule 4c, amended): install the
    /// residual obligations of the cross-unit imports; an empty set is not
    /// held. Like the other import setters this conveys no authority: the
    /// certificate check compares the table with the replayed homes.
    pub fn set_cross_unit_import_obligations(
        &mut self,
        obligations: BTreeMap<String, BTreeSet<CrossUnitObligation>>,
    ) {
        self.cross_unit_import_obligations = obligations
            .into_iter()
            .filter(|(_, held)| !held.is_empty())
            .collect();
    }

    #[must_use]
    pub fn cross_unit_import_obligations(
        &self,
    ) -> &BTreeMap<String, BTreeSet<CrossUnitObligation>> {
        self.lookups.whole("cross_unit_import_obligations");
        &self.cross_unit_import_obligations
    }

    /// Card CROSS-UNIT-OBLIGATION-CARRY: every held import obligation, for
    /// the carriage into a caller's unit frame. Each name is recorded as a
    /// found named read, not a whole-map read, so an environment holding
    /// none records nothing and a recorded name's restricted digest covers
    /// its obligations.
    #[must_use]
    pub fn carried_import_obligations(&self) -> Vec<(&String, &BTreeSet<CrossUnitObligation>)> {
        self.cross_unit_import_obligations
            .iter()
            .inspect(|(name, _)| self.lookups.name(name, true))
            .collect()
    }

    /// Card **CROSS-UNIT-RELATIONAL-IMPORT** (rule 4c, amended): install
    /// the imported relational dispositions. Like the other import setters
    /// this conveys no authority: the certificate check replays every home
    /// and compares the table whole.
    pub fn set_cross_unit_relational_imports(
        &mut self,
        imports: BTreeMap<String, CrossUnitRelationalImport>,
    ) {
        self.cross_unit_relational_imports = imports;
    }

    #[must_use]
    pub fn cross_unit_relational_imports(&self) -> &BTreeMap<String, CrossUnitRelationalImport> {
        self.lookups.whole("cross_unit_relational_imports");
        &self.cross_unit_relational_imports
    }

    /// Card CROSS-UNIT-RELATIONAL-IMPORT: every held relational import, for
    /// installing it in a caller's analysis. Each name is recorded as a found
    /// named read, not a whole-map read, so an environment holding none
    /// records nothing (as `carried_import_obligations`).
    #[must_use]
    pub fn held_relational_imports(&self) -> Vec<(&String, &CrossUnitRelationalImport)> {
        self.cross_unit_relational_imports
            .iter()
            .inspect(|(name, _)| self.lookups.name(name, true))
            .collect()
    }

    /// Card CROSS-UNIT-RELATIONAL-IMPORT: the standing of `name` here, read
    /// from the declared tables alone (never an import), recorded as a named
    /// read.
    #[must_use]
    pub fn base_standing(&self, name: &str) -> CrossUnitBaseStanding {
        let standing = CrossUnitBaseStanding {
            contract: self.functions.get(name).cloned(),
            relational: self.relational.get(name).cloned(),
        };
        self.lookups.name(
            name,
            standing.contract.is_some() || standing.relational.is_some(),
        );
        standing
    }

    pub fn set_link_resolution_sha256(&mut self, digest: Option<String>) {
        self.link_resolution_sha256 = digest;
    }

    #[must_use]
    pub fn link_resolution_sha256(&self) -> Option<&str> {
        self.link_resolution_sha256.as_deref()
    }

    /// Card LIBRARY-VERSION-HOLD-CURRENT-ROUTE-PENDING (rule 53): preserve the
    /// declarations withheld for a pin mismatch, each with its reason, when a
    /// gateway pass rebuilds an environment to withdraw ordinary
    /// declarations. The withheld calls were rewritten before the rebuild, and
    /// their refusal is described by the reason
    /// (`legacy_pin_hold::hold_description_for`): without the table every
    /// library version out of range, unreadable or ambiguous would read as a
    /// human-resolvable mismatch and publish `Pending` instead of `Unknown`.
    pub fn carry_pin_mismatch(&mut self, from: &Self) {
        self.pin_mismatch = from.pin_mismatch().clone();
        for (name, declared) in from.declared_revisions() {
            if declared.mode == crate::contract_revision::RevisionMode::Pinned
                && !from.evaluated_pins().contains(name)
            {
                self.revision.insert(name.clone(), declared.clone());
            }
        }
    }

    /// Preserve the separately validated cross-unit import channel when a
    /// gateway pass rebuilds an environment to withdraw ordinary declarations
    /// or to prove a recursive component. The caller's certificate still
    /// replays every imported home and its link-resolution premise.
    pub fn carry_cross_unit_imports(&mut self, from: &Self) {
        from.lookups.whole("carry_cross_unit_imports");
        self.inferred_imports = from.inferred_imports.clone();
        self.lifetime_imports = from.lifetime_imports.clone();
        self.cross_unit_import_identities = from.cross_unit_import_identities.clone();
        self.cross_unit_import_obligations = from.cross_unit_import_obligations.clone();
        self.cross_unit_relational_imports = from.cross_unit_relational_imports.clone();
        self.link_resolution_sha256 = from.link_resolution_sha256.clone();
    }

    /// Card PLATFORM-ONLY-DECLARATION-SCOPE: record that this environment,
    /// rebuilt from entries of `from`, holds what applies under `from`'s
    /// target, so facts reread from the declared texts are read under it too.
    pub fn carry_active_target(&mut self, from: &Self) {
        self.active_target.clone_from(&from.active_target);
    }

    /// Exact source inputs, declared as assumptions rather than verified facts.
    #[must_use]
    pub fn source_assumptions(&self) -> &BTreeMap<String, String> {
        self.lookups.whole("source_assumptions");
        &self.source_assumptions
    }

    /// Declares the exact trusted contract sources this environment was
    /// loaded from. Assumptions, not verified facts; the compiler's loader
    /// rechecks them against the declared text.
    pub fn set_source_assumptions(&mut self, sources: BTreeMap<String, String>) {
        self.source_assumptions = sources;
    }

    /// Provenance of every selected module that used contract inclusion
    /// (card CONTRACT-INHERIT). Empty for every environment loaded without it.
    #[must_use]
    pub fn inclusion_evidence(&self) -> &BTreeMap<String, ContractInclusionEvidence> {
        self.lookups.whole("inclusion_evidence");
        &self.inclusion_evidence
    }

    /// Declares the inclusion provenance of this environment's elaborated
    /// source assumptions. The contract loader rechecks it by replaying the
    /// elaboration from the retained texts.
    pub fn set_inclusion_evidence(
        &mut self,
        evidence: BTreeMap<String, ContractInclusionEvidence>,
    ) {
        self.inclusion_evidence = evidence;
    }

    /// Declarations awaiting human review (card W45-CONTRACT-DEFERRED-REVIEW),
    /// keyed by function name. None of them is in [`Self::functions`].
    #[must_use]
    pub fn pending_review(&self) -> &BTreeMap<String, PendingHumanReview> {
        self.lookups.whole("pending_review");
        &self.pending_review
    }

    /// Declares the environment's pending reviews. The contract loader
    /// rechecks them against the retained source text, exactly as it rechecks
    /// the function map.
    pub fn set_pending_review(&mut self, pending: BTreeMap<String, PendingHumanReview>) {
        self.pending_review = pending;
    }

    /// Card W45-CONTRACT-REVISION-MODE: the revision markers of every
    /// declaration that carries one. Every other declaration is pinned.
    #[must_use]
    pub fn declared_revisions(
        &self,
    ) -> &BTreeMap<String, crate::contract_revision::DeclaredRevision> {
        self.lookups.whole("declared_revisions");
        &self.revision
    }

    /// Declares the environment's revision markers. The contract loader
    /// rechecks them against the retained source text.
    pub fn set_declared_revisions(
        &mut self,
        revision: BTreeMap<String, crate::contract_revision::DeclaredRevision>,
    ) {
        self.revision = revision;
    }

    /// The effective revision mode of a declaration: pinned unless its
    /// markers make it flexible.
    #[must_use]
    pub fn revision_mode(&self, name: &str) -> crate::contract_revision::RevisionMode {
        self.lookups.name(name, self.revision.contains_key(name));
        self.revision
            .get(name)
            .map_or(crate::contract_revision::RevisionMode::Pinned, |declared| {
                declared.mode
            })
    }

    /// Card OPENSSL-PROVIDER-PLUGIN: every declaration's library version
    /// range, keyed by function name.
    #[must_use]
    pub fn library_versions(
        &self,
    ) -> &BTreeMap<String, crate::library_version::LibraryVersionBound> {
        self.lookups.whole("library_versions");
        &self.library_version
    }

    /// Card QUIRIN-AUDIT-CONNECT: every declaration's declared contract
    /// dependencies, keyed by function name.
    #[must_use]
    pub fn contract_dependencies(
        &self,
    ) -> &BTreeMap<String, Vec<crate::connect::DeclaredDependency>> {
        self.lookups.whole("contract_dependencies");
        &self.contract_dependency
    }

    /// Declares the environment's contract dependencies. The contract loader
    /// rechecks them against the retained source text.
    pub fn set_contract_dependencies(
        &mut self,
        dependencies: BTreeMap<String, Vec<crate::connect::DeclaredDependency>>,
    ) {
        self.contract_dependency = dependencies;
    }

    /// Declares the environment's library version ranges. The contract
    /// loader rechecks them against the retained source text.
    pub fn set_library_versions(
        &mut self,
        ranges: BTreeMap<String, crate::library_version::LibraryVersionBound>,
    ) {
        self.library_version = ranges;
    }

    /// Card W45-CONTRACT-REVISION-MODE: pinned declarations withheld because
    /// the audited source does not match their lock. None of them is in
    /// [`Self::functions`].
    #[must_use]
    pub fn pin_mismatch(&self) -> &BTreeMap<String, crate::contract_revision::PinMismatch> {
        self.lookups.whole("pin_mismatch");
        &self.pin_mismatch
    }

    /// Card W45-REVISION-PIN-ROUTES: declarations carrying an explicit
    /// `pinned` revision marker whose pin was evaluated and matched against an
    /// audited source.
    #[must_use]
    pub fn evaluated_pins(&self) -> &BTreeSet<String> {
        self.lookups.whole("evaluated_pins");
        &self.evaluated_pins
    }

    /// Card W45-REVISION-PIN-ROUTES: record that `name`'s explicit `pinned`
    /// revision marker was evaluated and matched against the audited source.
    /// A declaration without an explicit `pinned` marker is untouched so
    /// environments without one remain byte-identical.
    pub fn mark_pin_evaluated(&mut self, name: &str) {
        if self
            .revision
            .get(name)
            .is_some_and(|declared| declared.mode == crate::contract_revision::RevisionMode::Pinned)
        {
            self.evaluated_pins.insert(name.to_owned());
        }
    }

    /// Card W45-REVISION-PIN-ROUTES: record that the platform-scoped
    /// declaration `key`'s explicit `pinned` revision marker was evaluated and
    /// matched against the audited source.
    pub fn mark_platform_pin_evaluated(&mut self, key: &DeclarationKey) {
        if let Some(variant) = self
            .platform_functions
            .get_mut(&key.function)
            .into_iter()
            .flatten()
            .find(|variant| variant.scope.canonical() == key.scope && variant.withheld.is_none())
            && variant
                .revision
                .as_ref()
                .is_some_and(|d| d.mode == crate::contract_revision::RevisionMode::Pinned)
        {
            variant.pin_evaluated = true;
        }
    }

    /// Card W45-REVISION-PIN-ROUTES: whether `name` carries an explicit
    /// `pinned` revision marker that has not been evaluated against an audited
    /// source on this route (and has not already been withheld as a pin
    /// mismatch).
    #[must_use]
    pub fn is_unevaluated_pin(&self, name: &str) -> bool {
        let unevaluated = self.revision.get(name).is_some_and(|declared| {
            declared.mode == crate::contract_revision::RevisionMode::Pinned
        }) && !self.evaluated_pins.contains(name)
            && !self.pin_mismatch.contains_key(name);
        self.lookups.name(name, unevaluated);
        unevaluated
    }

    /// Card W45-REVISION-PIN-ROUTES: all declarations carrying an explicit
    /// `pinned` revision marker that have not been evaluated against an
    /// audited source (and are not already withheld as pin mismatches).
    #[must_use]
    pub fn unevaluated_pins(&self) -> BTreeSet<String> {
        self.lookups.whole("evaluated_pins");
        self.revision
            .iter()
            .filter(|(name, declared)| {
                declared.mode == crate::contract_revision::RevisionMode::Pinned
                    && !self.evaluated_pins.contains(name.as_str())
                    && !self.pin_mismatch.contains_key(name.as_str())
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// Withhold one pinned declaration of the function map because its pin
    /// does not match: the contract leaves `functions` and is recorded under
    /// [`Self::pin_mismatch`] with its module, reason and detail.
    ///
    /// # Errors
    ///
    /// Refuses a name that is not in the function map (already withheld,
    /// pending review, or never declared) and a declaration that is not
    /// pinned: a flexible contract is never withheld for its pin.
    pub fn withhold_for_pin_mismatch(
        &mut self,
        name: &str,
        module: String,
        reason: crate::contract_revision::PinMismatchReason,
        lock: Option<String>,
        detail: String,
    ) -> Result<(), String> {
        // Card OPENSSL-PROVIDER-PLUGIN: a library version range is checked
        // whatever the declaration's revision mode; card QUIRIN-AUDIT-CONNECT:
        // so is a declared contract dependency.
        if self.revision_mode(name) != crate::contract_revision::RevisionMode::Pinned
            && !reason.is_library_version()
            && !reason.is_dependency()
        {
            return Err(format!("`{name}` is flexible and has no pin to mismatch"));
        }
        // Card CALLEE-RETENTION-CLASS1: a pinned return-code disposition or
        // retaining declaration is withheld from its own table the same way,
        // and restored to it by [`Self::with_human_holds_in_force`].
        let (contract, relational, retaining) = if let Some(contract) = self.functions.remove(name)
        {
            (contract, None, None)
        } else if let Some(relational) = self.relational.remove(name) {
            let first = relational
                .classes
                .first()
                .map(|class| class.contract.clone())
                .ok_or_else(|| format!("`{name}` states no return-code class"))?;
            (first, Some(relational), None)
        } else if let Some(retaining) = self
            .retaining
            .remove(name)
            .or_else(|| self.guarded_retaining.remove(name))
        {
            (retaining.contract.clone(), None, Some(retaining))
        } else if let Some(arms) = self.literal_arms.remove(name) {
            let first = arms
                .first()
                .map(|arm| arm.contract.clone())
                .ok_or_else(|| format!("`{name}` states no literal arm"))?;
            (first, None, None)
        } else {
            return Err(format!("`{name}` is not a contract in force"));
        };
        self.evaluated_pins.remove(name);
        self.pin_mismatch.insert(
            name.to_owned(),
            crate::contract_revision::PinMismatch {
                module,
                contract,
                reason,
                lock,
                detail,
                relational,
                retaining,
            },
        );
        Ok(())
    }

    /// Card W45-REFUTED-CONTRACT-WITHDRAWAL: the declarations some analysed
    /// body refutes, keyed by function name. Each is still in
    /// [`Self::functions`]; its call sites are held.
    #[must_use]
    pub fn refuted_by_body(&self) -> &crate::contract_refutation::RefutationTable {
        self.lookups.whole("refuted_by_body");
        &self.refuted_by_body
    }

    /// Record an audit's refutation table. Only a name in force here (in the
    /// function map, a non-withheld platform variant, or a side-table
    /// relational/retaining contract) is kept: a table entry for a declaration
    /// not in force here (withheld for review or a pin, or never declared) has
    /// no call site to hold.
    pub fn set_refuted_by_body(&mut self, table: &crate::contract_refutation::RefutationTable) {
        // Card CONTRACT-PIN-PER-PLATFORM: a variant in force keeps the
        // refutation although the default is withheld; specialising to a
        // target drops it where the declaration that applies is withheld.
        // Card UNINIT-ARG-RELATIONAL-CONTRACT-NOT-APPLIED: relational and
        // retaining declarations are disjoint from `functions`, so keep their
        // refutations in force too.
        let in_force = |name: &str| {
            self.functions.contains_key(name)
                || self.relational.contains_key(name)
                || self.retaining.contains_key(name)
                || self.literal_arms.contains_key(name)
                || self.guarded_retaining.contains_key(name)
                || self
                    .platform_functions
                    .get(name)
                    .is_some_and(|variants| variants.iter().any(|v| v.withheld.is_none()))
        };
        for name in table.keys() {
            self.lookups.name(name, in_force(name));
        }
        self.refuted_by_body = table
            .iter()
            .filter(|(name, _)| in_force(name))
            .map(|(name, refutations)| (name.clone(), refutations.clone()))
            .collect();
    }

    /// Card W45-REVIEW-HOLD-CROSS-UNIT-REFUTATION: declarations withheld for a
    /// human act (`pending_review` or `pin_mismatch`) whose defining unit's
    /// body refutes them when checked in force.
    #[must_use]
    pub fn held_refuted_by_body(&self) -> &crate::contract_refutation::RefutationTable {
        self.lookups.whole("held_refuted_by_body");
        &self.held_refuted_by_body
    }

    /// Card W45-REVIEW-HOLD-CROSS-UNIT-REFUTATION: record cross-unit
    /// refutations of declarations currently withheld for a human act
    /// (`pending_review`, `pin_mismatch`, or a withheld platform variant).
    /// Only names withheld here are kept.
    pub fn set_held_refuted_by_body(
        &mut self,
        table: &crate::contract_refutation::RefutationTable,
    ) {
        let is_held = |name: &str| {
            self.pending_review.contains_key(name)
                || self.pin_mismatch.contains_key(name)
                || self
                    .platform_functions
                    .get(name)
                    .is_some_and(|variants| variants.iter().any(|v| v.withheld.is_some()))
        };
        for name in table.keys() {
            self.lookups.name(name, is_held(name));
        }
        self.held_refuted_by_body = table
            .iter()
            .filter(|(name, _)| is_held(name))
            .map(|(name, refutations)| (name.clone(), refutations.clone()))
            .collect();
    }

    /// Card W45-REVIEW-HOLD-PREEMPTS-STATEMENT-REFUSAL: this environment with
    /// every declaration withheld for a human act — awaiting review
    /// ([`Self::pending_review`]) or for a pin mismatch
    /// ([`Self::pin_mismatch`]) — in force as written, and nothing held.
    /// `None` when nothing is withheld for either reason.
    ///
    /// It is the environment the named human act would produce if it accepted
    /// every held declaration as written. The gateway analyses under it only
    /// to find the reasons that would still stand, and only ever joins them
    /// onto a `Pending` row; it never publishes a verdict from it. The
    /// refutation table is kept as it is: a name it lists stays held.
    #[must_use]
    pub fn with_human_holds_in_force(&self) -> Option<Self> {
        self.lookups.whole("with_human_holds_in_force");
        // Card CELL-PROTOCOL-RELEASE-WINDOW-FRAMES (rule 38g): a declared
        // callee frame holds the calls it would admit for a human act too.
        let frames_held = !self.cell_frames_accepted && !self.cell_frames().is_empty();
        if self.pending_review.is_empty() && self.pin_mismatch.is_empty() && !frames_held {
            return None;
        }
        let mut resolved = self.clone();
        resolved.cell_frames_accepted = true;
        for variant in resolved.platform_functions.values_mut().flatten() {
            if variant.withheld.is_some() {
                variant.withheld = None;
                variant.pin_evaluated = true;
            }
        }
        for (name, pending) in std::mem::take(&mut resolved.pending_review) {
            resolved.evaluated_pins.insert(name.clone());
            resolved.functions.insert(name, pending.contract);
        }
        for (name, withheld) in std::mem::take(&mut resolved.pin_mismatch) {
            resolved.evaluated_pins.insert(name.clone());
            // Card CALLEE-RETENTION-CLASS1: each declaration back in its own
            // table, never a disposition or a retention read as plain.
            if let Some(relational) = withheld.relational {
                resolved.relational.insert(name, relational);
            } else if let Some(retaining) = withheld.retaining {
                resolved.insert_retaining(name, retaining);
            } else {
                resolved.functions.insert(name, withheld.contract);
            }
        }
        // Card W45-REVIEW-HOLD-CROSS-UNIT-REFUTATION: a held declaration whose
        // defining unit's body refutes it once in force enters `refuted_by_body`
        // when the holds are lifted, so every cross-unit caller's second pass
        // withdraws it to `Unknown` rather than keeping it `Pending`.
        for (name, refutations) in std::mem::take(&mut resolved.held_refuted_by_body) {
            for refutation in refutations {
                crate::contract_refutation::insert_refutation(
                    &mut resolved.refuted_by_body,
                    &name,
                    refutation,
                );
            }
        }
        Some(resolved)
    }

    /// The contract of `name` in the function map. Card
    /// VERDICT-CONTRACT-DEPENDENCIES: the lookup is noted in the thread's
    /// consultation log when one is open (evidence only; it changes nothing
    /// this returns).
    #[must_use]
    pub fn contract(&self, name: &str) -> Option<&ResourceFunctionContract> {
        // A declared contract always wins, even if a redundant import was
        // offered. The gateway refuses conflicting evidence at admission.
        let found = if self.has_guarded_interface(name) {
            None
        } else {
            self.functions
                .get(name)
                .or_else(|| self.inferred_imports.get(name))
        };
        crate::contract_consultation::note(name, found.is_some());
        self.lookups.name(name, found.is_some());
        found
    }

    #[must_use]
    pub fn functions(&self) -> &BTreeMap<String, ResourceFunctionContract> {
        self.lookups.whole("functions");
        &self.functions
    }

    /// Card CG23-RELATIONAL-POSTCONDITIONS: the return-code dispositions in
    /// force, keyed by function name. None of them is in [`Self::functions`].
    #[must_use]
    pub fn relational(&self) -> &BTreeMap<String, crate::relational_post::RelationalContract> {
        self.lookups.whole("relational");
        &self.relational
    }

    /// The return-code disposition of `name`, if it has one.
    #[must_use]
    pub fn relational_contract(
        &self,
        name: &str,
    ) -> Option<&crate::relational_post::RelationalContract> {
        let found = self.relational.get(name);
        crate::contract_consultation::note(name, found.is_some());
        self.lookups.name(name, found.is_some());
        found
    }

    /// Install a return-code disposition for `name`. The name leaves the
    /// function map: one name has one reading.
    pub fn insert_relational(
        &mut self,
        name: impl Into<String>,
        contract: crate::relational_post::RelationalContract,
    ) {
        let name = name.into();
        self.lookups.name(&name, self.functions.contains_key(&name));
        self.functions.remove(&name);
        self.relational.insert(name, contract);
    }

    /// Mark the disposition of `name` withdrawn for `reason` (its own body
    /// contradicts it). Every call site then refuses.
    pub fn withdraw_relational(&mut self, name: &str, reason: String) {
        self.lookups.name(name, self.relational.contains_key(name));
        if let Some(contract) = self.relational.get_mut(name) {
            contract.withdrawn = Some(reason);
        }
    }

    /// Inline `quant variant { ... };` contracts (§C04.13.2a) in force, keyed
    /// by function name. None of them is in [`Self::functions`].
    #[must_use]
    pub fn quant_variants(
        &self,
    ) -> &BTreeMap<String, crate::quant_variant_contract::QuantVariantContract> {
        self.lookups.whole("quant_variants");
        &self.quant_variants
    }

    /// The inline `quant variant` contract of `name`, if it has one.
    #[must_use]
    pub fn quant_variant_contract(
        &self,
        name: &str,
    ) -> Option<&crate::quant_variant_contract::QuantVariantContract> {
        let found = self.quant_variants.get(name);
        crate::contract_consultation::note(name, found.is_some());
        self.lookups.name(name, found.is_some());
        found
    }

    /// Install an inline `quant variant` contract for `name`. The name leaves
    /// `functions` and `relational`: one name has one reading.
    pub fn insert_quant_variant(
        &mut self,
        name: impl Into<String>,
        contract: crate::quant_variant_contract::QuantVariantContract,
    ) {
        let name = name.into();
        self.lookups.name(&name, self.functions.contains_key(&name));
        self.functions.remove(&name);
        self.relational.remove(&name);
        self.quant_variants.insert(name, contract);
    }

    /// Card CALLEE-RETENTION-CLASS1: the declarations with retention clauses,
    /// keyed by function name. None of them is in [`Self::functions`].
    #[must_use]
    pub fn retaining(&self) -> &BTreeMap<String, crate::retained_by::RetainingContract> {
        self.lookups.whole("retaining");
        &self.retaining
    }

    /// Explicit S3/introspection access. This table supplies no ready effects.
    #[must_use]
    pub fn guarded_retaining(&self) -> &BTreeMap<String, crate::retained_by::RetainingContract> {
        self.lookups.whole("guarded_retaining");
        &self.guarded_retaining
    }
    pub fn carry_guarded_identities(&mut self, from: &Self) {
        from.lookups.whole("carry_guarded_identities");
        self.declared_guarded
            .extend(from.declared_guarded.iter().cloned());
    }
    #[must_use]
    pub fn declared_guarded(&self) -> &BTreeSet<String> {
        self.lookups.whole("declared_guarded");
        &self.declared_guarded
    }
    #[must_use]
    pub fn has_guarded_interface(&self, name: &str) -> bool {
        // Card R130-CFL-ARENA-EXT: an owned-unless declaration is an
        // interface no inference may replace either.
        let found = self.declared_guarded.contains(name)
            || self.owned_unless.contains_key(name)
            || self.literal_arms.contains_key(name)
            || self.guarded_retaining.contains_key(name)
            || self
                .pin_mismatch
                .get(name)
                .and_then(|p| p.retaining.as_ref())
                .is_some_and(|c| c.is_condition_bearing());
        self.lookups.name(name, found);
        found
    }
    pub fn lifetime_declarations(
        &self,
    ) -> impl Iterator<Item = (&String, &crate::retained_by::RetainingContract)> {
        self.lookups.whole("lifetime_declarations");
        self.retaining
            .iter()
            .chain(&self.guarded_retaining)
            .filter(|(_, c)| c.lifetime.is_some())
    }
    /// Card **MK-EVENT-CELL-CROSS-FUNCTION** (gateway rule 38c, §C04.6.3):
    /// every record's declared cell protocols with the declarations stating
    /// them. Two declarations stating different protocols for one record leave
    /// that record out: no protocol is read for it (fail-closed). Card
    /// **CELL-PROTOCOL-PER-END-GUARDS** (rule 38f): a record's protocols are
    /// one per guard, compared as a whole, in the loader's sorted order.
    #[must_use]
    pub fn cell_protocols(
        &self,
    ) -> BTreeMap<String, (BTreeSet<String>, Vec<crate::descriptor_cell::CellProtocol>)> {
        self.lookups.whole("cell_protocols");
        type Stated = (BTreeSet<String>, Vec<crate::descriptor_cell::CellProtocol>);
        let mut out: BTreeMap<String, Stated> = BTreeMap::new();
        let mut conflicting = BTreeSet::new();
        for (host, declaration) in self.lifetime_declarations() {
            let mut stated: BTreeMap<String, Vec<crate::descriptor_cell::CellProtocol>> =
                BTreeMap::new();
            for protocol in declaration.lifetime.iter().flat_map(|l| &l.cells) {
                stated
                    .entry(protocol.record.clone())
                    .or_default()
                    .push(protocol.clone());
            }
            for (record, mut protocols) in stated {
                protocols.sort();
                match out.get_mut(&record) {
                    Some((hosts, known)) if *known == protocols => {
                        hosts.insert(host.clone());
                    }
                    Some(_) => {
                        conflicting.insert(record);
                    }
                    None => {
                        out.insert(record, (BTreeSet::from([host.clone()]), protocols));
                    }
                }
            }
        }
        out.retain(|record, _| !conflicting.contains(record));
        out
    }
    /// Card **CELL-PROTOCOL-RELEASE-WINDOW-FRAMES** (gateway rule 38g,
    /// §C04.6.4): every record's declared callee frames with the declarations
    /// stating them. A declaration states a record's frames beside its
    /// protocol, so the frames are compared as the protocols are: a record
    /// keeps its frames only where it keeps its protocol
    /// ([`Self::cell_protocols`]) and every declaration stating that protocol
    /// states the same callees (fail-closed: otherwise none).
    #[must_use]
    pub fn cell_frames(&self) -> BTreeMap<String, BTreeSet<String>> {
        self.lookups.whole("cell_frames");
        let protocols = self.cell_protocols();
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut conflicting = BTreeSet::new();
        for (_, declaration) in self.lifetime_declarations() {
            let Some(lifetime) = &declaration.lifetime else {
                continue;
            };
            let records = lifetime
                .cells
                .iter()
                .map(|protocol| protocol.record.clone())
                .collect::<BTreeSet<_>>();
            for record in records {
                let callees = lifetime
                    .frames
                    .iter()
                    .filter(|frame| frame.record == record)
                    .map(|frame| frame.callee.clone())
                    .collect::<BTreeSet<_>>();
                if seen.insert(record.clone()) {
                    out.insert(record, callees);
                } else if out.get(&record) != Some(&callees) {
                    conflicting.insert(record);
                }
            }
        }
        out.retain(|record, callees| {
            !conflicting.contains(record) && protocols.contains_key(record) && !callees.is_empty()
        });
        out
    }

    /// Whether a human act's acceptance of every declared callee frame is in
    /// force (rule 38g; only [`Self::with_human_holds_in_force`] sets it).
    #[must_use]
    pub fn cell_frames_accepted(&self) -> bool {
        self.cell_frames_accepted
    }

    /// Enforce the partition even for deserialized inputs, before any legacy
    /// prepass can read the raw retaining table.
    pub fn validate_lifetime_partition(&self) -> Result<(), String> {
        self.lookups.whole("validate_lifetime_partition");
        if self.lifetime_imports.iter().any(|(name, summary)| {
            (summary.effects.is_empty() && summary.removals.is_empty())
                || (!summary.effects.is_empty() && !summary.removals.is_empty())
                || summary.contract.result != ResourceReturnMode::None
                || summary
                    .contract
                    .parameters
                    .iter()
                    .any(|p| !matches!(p, ResourceParameterMode::Borrowed))
                || summary.holder_frames.iter().any(|f| {
                    f.parameter >= summary.contract.parameters.len()
                        || f.record.is_empty()
                        || f.fields.len() != 1
                })
                || summary.removals.len() > 4096
                || summary.removals.iter().any(|r| {
                    r.retained >= summary.contract.parameters.len()
                        || r.holder >= summary.contract.parameters.len()
                })
                || self.inferred_imports.contains_key(name)
                || self.functions.contains_key(name)
                || self.inferred_lifetimes.contains_key(name)
                || self.has_guarded_interface(name)
                || self.retaining.contains_key(name)
        }) || self.retaining.values().any(|c| c.is_condition_bearing())
            || self.declared_guarded.iter().any(|name| {
                self.functions.contains_key(name)
                    || self.inferred_lifetimes.contains_key(name)
                    || self.retaining.contains_key(name)
            })
            || self.pin_mismatch.iter().any(|(name, p)| {
                p.retaining
                    .as_ref()
                    .is_some_and(|c| c.is_condition_bearing())
                    && !self.declared_guarded.contains(name)
            })
            || self.guarded_retaining.iter().any(|(name, c)| {
                !c.is_condition_bearing()
                    || !self.declared_guarded.contains(name)
                    || self.functions.contains_key(name)
                    || self.inferred_lifetimes.contains_key(name)
                    || self.retaining.contains_key(name)
            })
        {
            return Err("guarded lifetime declarations are not in their exclusive S3 table".into());
        }
        Ok(())
    }

    #[must_use]
    pub fn inferred_lifetimes(
        &self,
    ) -> &BTreeMap<String, crate::loop_lifetime::InferredLifetimeSummary> {
        self.lookups.whole("inferred_lifetimes");
        &self.inferred_lifetimes
    }
    pub fn insert_inferred_lifetime(
        &mut self,
        name: String,
        summary: crate::loop_lifetime::InferredLifetimeSummary,
    ) {
        if self.has_guarded_interface(&name) {
            return;
        }
        self.functions.remove(&name);
        self.inferred_lifetimes.insert(name, summary);
    }

    /// The retaining declaration of `name`, if it has one.
    #[must_use]
    pub fn retaining_contract(&self, name: &str) -> Option<&crate::retained_by::RetainingContract> {
        // Conditional prerequisites require the explicit S3 consumer. An
        // unconditional type footprint changes no custody/callback effect;
        // only the forwarding reader consumes that separately scoped assertion.
        let found = self.retaining.get(name).filter(|c| {
            c.lifetime
                .as_ref()
                .is_none_or(|l| l.blocks.is_empty() && l.bindings.is_empty())
        });
        crate::contract_consultation::note(name, found.is_some());
        self.lookups.name(name, found.is_some());
        found
    }

    /// S3 declarations are withheld from legacy custody/callback consumers.
    /// Reading this table is not evidence that its guarded obligations hold.
    #[must_use]
    pub fn lifetime_contract(&self, name: &str) -> Option<&crate::retained_by::RetainingContract> {
        let found = self
            .guarded_retaining
            .get(name)
            .or_else(|| self.retaining.get(name))
            .filter(|c| c.lifetime.is_some());
        crate::contract_consultation::note(name, found.is_some());
        self.lookups.name(name, found.is_some());
        found
    }

    /// Card CALLEE-RETENTION-CLASS1: carry `from`'s return-code dispositions
    /// and retaining declarations into this environment, except the names
    /// `withdrawn` holds. An environment rebuilt from another's function map
    /// (a unit's withdrawals) keeps them this way, so a withdrawal of one name
    /// never drops every other declaration of those tables.
    pub fn carry_side_declarations(&mut self, from: &Self, withdrawn: impl Fn(&str) -> bool) {
        from.lookups.whole("carry_side_declarations");
        self.declared_guarded
            .extend(from.declared_guarded.iter().cloned());
        self.inferred_lifetimes.extend(
            from.inferred_lifetimes
                .iter()
                .filter(|(name, _)| !withdrawn(name))
                .map(|(name, summary)| (name.clone(), summary.clone())),
        );
        for (name, contract) in &from.relational {
            if !withdrawn(name) {
                self.relational.insert(name.clone(), contract.clone());
            }
        }
        for (name, contract) in &from.quant_variants {
            if !withdrawn(name) {
                self.insert_quant_variant(name.clone(), contract.clone());
            }
        }
        // Card CELL-GUARD-RESULT-RANGE-CHECKED: the route's derived result
        // sets travel with the side tables.
        for (name, fact) in &from.result_ranges {
            if !withdrawn(name) {
                self.result_ranges.insert(name.clone(), fact.clone());
            }
        }
        for (name, contract) in from.retaining.iter().chain(&from.guarded_retaining) {
            if !withdrawn(name) {
                self.insert_retaining(name.clone(), contract.clone());
            }
        }
        // Card R130-CFL-ARENA-EXT: an owned-unless declaration a unit does
        // not withdraw stays in force.
        for (name, declaration) in &from.owned_unless {
            if !withdrawn(name) {
                self.owned_unless.insert(name.clone(), declaration.clone());
            }
        }
        // Card ONIGMO-REGION-FREE-ARRAYS-ARM: multi-arm literal declarations
        // travel with the side tables.
        for (name, arms) in &from.literal_arms {
            if !withdrawn(name) {
                self.literal_arms.insert(name.clone(), arms.clone());
            }
        }
        // Card CUSTODY-BREAKAGE-HELPER-ADOPTION: derived helper adoptions
        // travel with the side tables.
        for (name, adoption) in &from.helper_adoptions {
            if !withdrawn(name) {
                self.helper_adoptions.insert(name.clone(), adoption.clone());
            }
        }
        // Card OUT-PARAM-ON-RETURN-INIT: a return-correlated write travels
        // with its declaration, and a withdrawn declaration drops it.
        for (name, written) in &from.written_on_return {
            if !withdrawn(name) {
                self.written_on_return.insert(name.clone(), written.clone());
            }
        }
    }

    /// Card **SLOT-MOVE-AND-INTERIOR-BORROW** (gateway rule 13a): remove
    /// `name`'s declaration from the function map and the retaining table, so
    /// every call site of this environment sees an uncontracted callee. Used
    /// for a translation unit whose own body of `name` does not validate a
    /// declared slot or borrowed-result clause.
    pub fn withdraw_declaration(&mut self, name: &str) {
        self.lookups.name(name, self.functions.contains_key(name));
        self.inferred_lifetimes.remove(name);
        self.functions.remove(name);
        self.retaining.remove(name);
        self.guarded_retaining.remove(name);
        self.owned_unless.remove(name);
        self.literal_arms.remove(name);
        self.helper_adoptions.remove(name);
        self.written_on_return.remove(name);
        // Card PLATFORM-ONLY-DECLARATION-SCOPE: nor does a target bring a
        // scoped declaration of the name back.
        self.platform_functions.remove(name);
    }

    /// Install a retaining declaration for `name`. The name leaves the
    /// function map: one name has one reading.
    pub fn insert_retaining(
        &mut self,
        name: impl Into<String>,
        contract: crate::retained_by::RetainingContract,
    ) {
        let name = name.into();
        if !contract.is_condition_bearing() && self.has_guarded_interface(&name) {
            return;
        }
        self.functions.remove(&name);
        self.inferred_lifetimes.remove(&name);
        if contract.is_condition_bearing() {
            self.declared_guarded.insert(name.clone());
            self.retaining.remove(&name);
            self.guarded_retaining.insert(name, contract);
        } else {
            self.guarded_retaining.remove(&name);
            self.retaining.insert(name, contract);
        }
    }
}

#[cfg(test)]
mod contract_union_tests {
    use super::*;

    fn borrowed_two_param() -> ResourceFunctionContract {
        ResourceFunctionContract::new(
            [
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ],
            ResourceReturnMode::None,
        )
    }

    #[test]
    fn union_merges_orthogonal_facets_commutatively_and_idempotently() {
        let mut a = borrowed_two_param();
        a.written.insert(1);
        a.field_unchanged.push(FieldUnchangedEffect {
            param_index: 0,
            field_path: vec!["max_size".into()],
        });
        a.simd_align_bytes = Some(16);

        let mut b = borrowed_two_param();
        b.event_registrations.push(EventRegistrationEffect {
            loop_param: 0,
            owner_param: 1,
            op: EventRegistrationOp::Register,
        });
        b.confined_writes.insert(0);

        let ab = a.try_union(&b).expect("compatible facets must union");
        let ba = b.try_union(&a).expect("union must be commutative");
        assert_eq!(ab, ba);
        assert_eq!(ab.try_union(&ab).expect("idempotent"), ab);
        assert!(ab.written.contains(&1));
        assert!(ab.confined_writes.contains(&0));
        assert_eq!(ab.simd_align_bytes, Some(16));
        assert_eq!(ab.field_unchanged.len(), 1);
        assert_eq!(ab.event_registrations.len(), 1);
    }

    #[test]
    fn union_refuses_custody_and_facet_contradictions_fail_closed() {
        let released = ResourceFunctionContract::new(
            [
                ResourceParameterMode::Released { nullable: false },
                ResourceParameterMode::Borrowed,
            ],
            ResourceReturnMode::None,
        );
        assert_eq!(
            borrowed_two_param().try_union(&released),
            Err(ContractUnionConflict::ParameterModeMismatch)
        );

        let owned_ret = ResourceFunctionContract::new(
            [
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ],
            ResourceReturnMode::Owned { nullable: true },
        );
        assert_eq!(
            borrowed_two_param().try_union(&owned_ret),
            Err(ContractUnionConflict::ReturnModeMismatch)
        );

        let mut reg = borrowed_two_param();
        reg.event_registrations.push(EventRegistrationEffect {
            loop_param: 0,
            owner_param: 1,
            op: EventRegistrationOp::Register,
        });
        let mut unreg = borrowed_two_param();
        unreg.event_registrations.push(EventRegistrationEffect {
            loop_param: 0,
            owner_param: 1,
            op: EventRegistrationOp::Unregister,
        });
        assert_eq!(
            reg.try_union(&unreg),
            Err(ContractUnionConflict::EventRegistrationConflict {
                loop_param: 0,
                owner_param: 1,
            })
        );

        let mut neutral = borrowed_two_param();
        neutral.counted_users.neutral = true;
        let mut active = borrowed_two_param();
        active.counted_users.effects.insert(
            0,
            UserOperation {
                effect: UserEffect::Added,
                counter: "users".into(),
            },
        );
        assert_eq!(
            neutral.try_union(&active),
            Err(ContractUnionConflict::CountedUserConflict)
        );
    }

    #[test]
    fn resource_contracts_union_functions_from_is_atomic() {
        let mut left = ResourceContracts::default();
        let mut f_a = borrowed_two_param();
        f_a.written.insert(1);
        left.insert_contract("f", f_a);

        let mut right = ResourceContracts::default();
        let mut f_b = borrowed_two_param();
        f_b.event_registrations.push(EventRegistrationEffect {
            loop_param: 0,
            owner_param: 1,
            op: EventRegistrationOp::Register,
        });
        right.insert_contract("f", f_b);

        left.union_functions_from(&right)
            .expect("compatible bundle union");
        let merged = left.contract("f").expect("f present");
        assert!(merged.written.contains(&1));
        assert_eq!(merged.event_registrations.len(), 1);

        // Conflicting second bundle must leave `left` completely untouched.
        let mut bad = ResourceContracts::default();
        bad.insert_contract("g", borrowed_two_param());
        let mut f_bad = borrowed_two_param();
        f_bad.event_registrations.push(EventRegistrationEffect {
            loop_param: 0,
            owner_param: 1,
            op: EventRegistrationOp::Unregister,
        });
        bad.insert_contract("f", f_bad);
        assert!(left.union_functions_from(&bad).is_err());
        assert!(left.contract("g").is_none());
    }

    #[test]
    fn callback_return_out_union_and_projection_fail_closed() {
        use crate::relational_post::{RelationOp, ReturnRelation};

        let mut a = borrowed_two_param();
        let eff = CallbackReturnOutEffect {
            holder_param: 0,
            struct_tag: "cio_ctx".into(),
            field_name: "log_cb".into(),
            return_relation: ReturnRelation::new(RelationOp::Eq, 0),
            out_param: 1,
            nullable: false,
        };
        a.callback_return_outs.push(eff.clone());

        let b = borrowed_two_param();
        let merged = a
            .try_union(&b)
            .expect("compatible callback_return_out must union");
        assert_eq!(merged, b.try_union(&a).expect("union must be commutative"));
        assert_eq!(merged.callback_return_outs, vec![eff.clone()]);
        assert!(merged.custody_projection().callback_return_outs.is_empty());

        let mut conflicting = borrowed_two_param();
        conflicting
            .callback_return_outs
            .push(CallbackReturnOutEffect {
                nullable: true,
                ..eff
            });
        assert_eq!(
            a.try_union(&conflicting),
            Err(ContractUnionConflict::CallbackReturnOutConflict { out_param: 1 })
        );
    }

    #[test]
    fn conditional_release_union_and_projection_fail_closed() {
        use crate::relational_post::{RelationOp, ReturnRelation};

        let mut a = borrowed_two_param();
        let eff = ConditionalReleaseEffect {
            param_index: 0,
            return_relation: ReturnRelation::new(RelationOp::Eq, 0),
            nullable: true,
        };
        a.conditional_releases.push(eff);

        let b = borrowed_two_param();
        let merged = a
            .try_union(&b)
            .expect("compatible conditional_release must union");
        assert_eq!(merged, b.try_union(&a).expect("union must be commutative"));
        assert_eq!(merged.conditional_releases, vec![eff]);
        assert!(merged.custody_projection().conditional_releases.is_empty());

        let mut conflicting_null = borrowed_two_param();
        conflicting_null
            .conditional_releases
            .push(ConditionalReleaseEffect {
                nullable: false,
                ..eff
            });
        assert_eq!(
            a.try_union(&conflicting_null),
            Err(ContractUnionConflict::ConditionalReleaseConflict { parameter: 0 })
        );

        let mut conflicting_guard = borrowed_two_param();
        conflicting_guard
            .conditional_releases
            .push(ConditionalReleaseEffect {
                return_relation: ReturnRelation::new(RelationOp::Ne, 0),
                ..eff
            });
        assert_eq!(
            a.try_union(&conflicting_guard),
            Err(ContractUnionConflict::ConditionalReleaseConflict { parameter: 0 })
        );
    }

    #[test]
    fn struct_field_arena_return_union_serde_and_projection_fail_closed() {
        let mut a = borrowed_two_param();
        let eff = StructFieldArenaReturnEffect {
            base_param: 0,
            field_name: "arena".to_owned(),
            nullable: true,
        };
        a.struct_field_arena_return = Some(eff.clone());

        let b = borrowed_two_param();
        let merged = a
            .try_union(&b)
            .expect("compatible struct_field_arena_return must union");
        assert_eq!(merged, b.try_union(&a).expect("union must be commutative"));
        assert_eq!(merged.struct_field_arena_return, Some(eff.clone()));
        assert!(
            merged
                .custody_projection()
                .struct_field_arena_return
                .is_none()
        );

        // Identical clauses union cleanly.
        assert_eq!(a.try_union(&a).expect("identical clauses must union"), a);

        // Any mismatch (nullability, field name, or base_param) conflicts fail-closed.
        let mut conflicting_null = borrowed_two_param();
        conflicting_null.struct_field_arena_return = Some(StructFieldArenaReturnEffect {
            nullable: false,
            ..eff.clone()
        });
        assert_eq!(
            a.try_union(&conflicting_null),
            Err(ContractUnionConflict::StructFieldArenaReturnConflict)
        );

        let mut conflicting_field = borrowed_two_param();
        conflicting_field.struct_field_arena_return = Some(StructFieldArenaReturnEffect {
            field_name: "pool".to_owned(),
            ..eff.clone()
        });
        assert_eq!(
            a.try_union(&conflicting_field),
            Err(ContractUnionConflict::StructFieldArenaReturnConflict)
        );

        // Backward-compatible serde: `None` omits the field; `Some` round-trips.
        let plain_json = serde_json::to_string(&b).expect("plain contract serializes");
        assert!(!plain_json.contains("struct_field_arena_return"));
        let a_json = serde_json::to_string(&a).expect("effectful contract serializes");
        assert!(a_json.contains("struct_field_arena_return"));
        let roundtrip: ResourceFunctionContract =
            serde_json::from_str(&a_json).expect("effectful contract deserializes");
        assert_eq!(roundtrip, a);
    }

    #[test]
    fn multi_parent_borrow_union_serde_and_projection_fail_closed() {
        let mut a = borrowed_two_param();
        let eff = MultiParentBorrowEffect {
            parent_params: vec![0, 1],
            nullable: true,
        };
        a.multi_parent_borrow = Some(eff.clone());
        let b = borrowed_two_param();

        let merged = a
            .try_union(&b)
            .expect("compatible multi_parent_borrow must union");
        assert_eq!(merged.multi_parent_borrow, Some(eff.clone()));
        assert_eq!(
            b.try_union(&a)
                .expect("symmetric union")
                .multi_parent_borrow,
            Some(eff.clone())
        );
        assert_eq!(a.try_union(&a).expect("idempotent union"), a);
        assert_eq!(merged.custody_projection().multi_parent_borrow, None);

        let mut conflicting_null = borrowed_two_param();
        conflicting_null.multi_parent_borrow = Some(MultiParentBorrowEffect {
            nullable: false,
            ..eff.clone()
        });
        assert_eq!(
            a.try_union(&conflicting_null),
            Err(ContractUnionConflict::MultiParentBorrowConflict)
        );

        let mut conflicting_parents = borrowed_two_param();
        conflicting_parents.multi_parent_borrow = Some(MultiParentBorrowEffect {
            parent_params: vec![0],
            ..eff.clone()
        });
        assert_eq!(
            a.try_union(&conflicting_parents),
            Err(ContractUnionConflict::MultiParentBorrowConflict)
        );

        // Backward-compatible serde: `None` omits the field; `Some` round-trips.
        let plain_json = serde_json::to_string(&b).expect("plain contract serializes");
        assert!(!plain_json.contains("multi_parent_borrow"));
        let a_json = serde_json::to_string(&a).expect("effectful contract serializes");
        assert!(a_json.contains("multi_parent_borrow"));
        let roundtrip: ResourceFunctionContract =
            serde_json::from_str(&a_json).expect("effectful contract deserializes");
        assert_eq!(roundtrip, a);
    }

    #[test]
    fn errno_write_set_union_serde_and_projection_fail_closed() {
        let mut a = borrowed_two_param();
        let ws = ErrnoWriteSet::MayStore(BTreeSet::from(["34".to_owned()]));
        a.errno_write_set = Some(ws.clone());
        let b = borrowed_two_param();

        let merged = a
            .try_union(&b)
            .expect("compatible errno_write_set must union");
        assert_eq!(merged.errno_write_set, Some(ws.clone()));
        assert_eq!(
            b.try_union(&a).expect("symmetric union").errno_write_set,
            Some(ws)
        );
        assert_eq!(a.try_union(&a).expect("idempotent union"), a);
        assert_eq!(merged.custody_projection().errno_write_set, None);

        let mut conflicting = borrowed_two_param();
        conflicting.errno_write_set = Some(ErrnoWriteSet::NoStoreOnSuccess);
        assert_eq!(
            a.try_union(&conflicting),
            Err(ContractUnionConflict::ErrnoWriteSetConflict)
        );

        let plain_json = serde_json::to_string(&b).expect("plain contract serializes");
        assert!(!plain_json.contains("errno_write_set"));
        let a_json = serde_json::to_string(&a).expect("errno_write_set contract serializes");
        assert!(a_json.contains("errno_write_set"));
        let roundtrip: ResourceFunctionContract =
            serde_json::from_str(&a_json).expect("errno_write_set contract deserializes");
        assert_eq!(roundtrip, a);
    }

    #[test]
    fn realloc_reads_before_free_union_serde_and_projection() {
        let base = ResourceFunctionContract::new(
            [
                ResourceParameterMode::Owned { nullable: false },
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ],
            ResourceReturnMode::Reallocated {
                parameter: 0,
                nullable: true,
            },
        );
        let mut a = base.clone();
        a.realloc_reads_before_free.insert(1);
        let mut b = base.clone();
        b.realloc_reads_before_free.insert(2);

        let merged = a
            .try_union(&b)
            .expect("compatible realloc_reads_before_free must union");
        assert!(merged.realloc_tolerates_co_actual(1));
        assert!(merged.realloc_tolerates_co_actual(2));
        assert!(!merged.realloc_tolerates_co_actual(0));
        assert!(
            merged
                .custody_projection()
                .realloc_reads_before_free
                .is_empty()
        );

        // Backward-compatible serde: empty set omits the field; non-empty round-trips.
        let base_json = serde_json::to_string(&base).expect("base contract serializes");
        assert!(!base_json.contains("realloc_reads_before_free"));
        let a_json = serde_json::to_string(&a).expect("tolerant contract serializes");
        assert!(a_json.contains("realloc_reads_before_free"));
        let roundtrip: ResourceFunctionContract =
            serde_json::from_str(&a_json).expect("tolerant contract deserializes");
        assert_eq!(roundtrip, a);
    }

    #[test]
    fn null_when_param_null_union_serde_and_projection() {
        let base = ResourceFunctionContract::new(
            [
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ],
            ResourceReturnMode::Owned { nullable: true },
        );
        let mut a = base.clone();
        a.null_when_param_null.insert(0);
        let mut b = base.clone();
        b.null_when_param_null.insert(1);

        let merged = a
            .try_union(&b)
            .expect("compatible null_when_param_null must union");
        assert!(merged.null_when_param_null.contains(&0));
        assert!(merged.null_when_param_null.contains(&1));
        assert!(merged.custody_projection().null_when_param_null.is_empty());

        // Backward-compatible serde: empty set omits the field; non-empty round-trips.
        let base_json = serde_json::to_string(&base).expect("base contract serializes");
        assert!(!base_json.contains("null_when_param_null"));
        let a_json = serde_json::to_string(&a).expect("conditional-null contract serializes");
        assert!(a_json.contains("null_when_param_null"));
        let roundtrip: ResourceFunctionContract =
            serde_json::from_str(&a_json).expect("conditional-null contract deserializes");
        assert_eq!(roundtrip, a);
    }
}
