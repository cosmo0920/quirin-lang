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

//! Card GATEWAY-ANALYSIS-PATH-OPTIMIZATION: the abstract state and the
//! transfer functions: pointers, derivations, entry custody, exit
//! observations and the flow analysis over a CFG.
//!
//! Moved verbatim from `legacy_c.rs` (only visibility widened to
//! `pub(super)` where the parent or a sibling module reads an item).

use super::*;

#[path = "legacy_out_slot_call_write.rs"]
pub(crate) mod out_slot_call_write;

// UNTRACKED-BASE-NULL-JOIN-DISCHARGE hook (rule 83).
#[path = "legacy_null_join.rs"]
pub(super) mod null_join_route;

// Binding-status correlation for RELEASED sites across null-cleared joins.
#[path = "legacy_released_binding.rs"]
pub(super) mod released_binding_route;

// Card CB-1 (rule 74q): a refused out-slot store withholds what it stored.
#[path = "legacy_unsanctioned_store_sink.rs"]
pub(super) mod unsanctioned_store_sink;

// Card CUSTODY-BREAKAGE-OUT-PARAMETER-SINK: per-site delivery for a sanctioned
// out slot holding a join of mutually exclusive fresh sites.
#[path = "legacy_widened_out_slot.rs"]
pub(super) mod widened_out_slot;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct AbstractPointer {
    pub(super) targets: BTreeSet<usize>,
    pub(super) unknown: bool,
    pub(super) may_be_null: bool,
    /// Card W43-LIBC-RESULT-ALIAS: whether this binding *is* its targets'
    /// identity or a non-owning pointer derived from them by a declared
    /// [`ResourceReturnMode::Derived`] result. Copied by every alias, joined by
    /// [`Derivation::join`].
    pub(super) derivation: Derivation,
}

/// How a pointer binding relates to the resource identities it targets.
///
/// Card W43-LIBC-RESULT-ALIAS. A `Derived` binding shares its base's targets,
/// so releasing the base invalidates it through the ordinary site status, but
/// it owns nothing: a release, escape, consumption, store or reallocation
/// through it is never applied to the base (see [`derived_custody_refusal`]),
/// its null test narrows only itself, and its nullness never flows back onto
/// the base's site.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Derivation {
    /// The binding denotes its targets' identities themselves.
    #[default]
    Identity,
    /// The binding was produced by a declared derived result, or (card
    /// W43-INDEX-TRAVERSAL) by pointer arithmetic on a binding.
    Derived {
        extent: DerivedExtent,
        const_dropped: bool,
        /// Card W43-RESULT-ALIAS-RETURNED: whether some derivation step on
        /// the way here may return NULL for a non-null base (`strchr`). It is
        /// the *relative* nullness a derived-result summary states, kept apart
        /// from [`AbstractPointer::may_be_null`], which also carries the base's
        /// own nullness. It is joined by disjunction and never narrowed, so it
        /// can only over-state the summary's `nullable`. No custody rule reads
        /// it.
        nullable: bool,
        /// Card W43-INDEX-TRAVERSAL: what pointer arithmetic did to the binding.
        stepped: Stepped,
    },
    /// Different paths disagree. Treated as derived wherever that refuses, and
    /// never as derived where that would accuse.
    Mixed,
}

/// Card **W43-INDEX-TRAVERSAL**: what pointer arithmetic did to a derived
/// binding's position in its object.
///
/// `No` is every derivation card W43-LIBC-RESULT-ALIAS made, and behaves
/// exactly as it did. The two stepped values describe a binding that went
/// through at least one `P++`, `P += E`, `P = Q ± E` or `*P++`:
///
/// * `Forward` — every step moved it forward by a positive literal amount, so
///   it lies strictly after the pointer it started from. Releasing it is an
///   `invalid_release` candidate, as an interior result's release is.
/// * `Any` — it may lie anywhere in its object, the start included: some step
///   went backward or by a variable amount, or a path joined it with the base
///   identity itself (a loop's entry edge). Releasing it is refused, never
///   accused, because it may be the value the allocator returned.
///
/// The join keeps the two families apart: a stepped binding joined with an
/// unstepped derived one is `Mixed`, so the lattice stays a lattice (see
/// [`Derivation::join`]) and no existing derived result changes its answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Stepped {
    #[default]
    No,
    Forward,
    Any,
}

impl Derivation {
    pub(super) const fn is_identity(self) -> bool {
        matches!(self, Self::Identity)
    }

    /// Card **W43-RESULT-ALIAS-CONST-WRITE**: whether this binding's
    /// derivation chain dropped a `const` qualifier (e.g. `strchr` returning
    /// `char *` from `const char *`).
    pub(super) const fn is_const_dropped(self) -> bool {
        matches!(
            self,
            Self::Derived {
                const_dropped: true,
                ..
            }
        )
    }

    /// Card **W43-INDEX-TRAVERSAL**: the derivation of `P ± E` over a binding
    /// of this derivation. Always interior; a mixed base stays mixed.
    pub(super) fn step(self, forward: bool) -> Self {
        let movement = if forward {
            Stepped::Forward
        } else {
            Stepped::Any
        };
        match self {
            Self::Identity => Self::Derived {
                extent: DerivedExtent::Interior,
                const_dropped: false,
                // Arithmetic on a non-null pointer never makes it null.
                nullable: false,
                stepped: movement,
            },
            Self::Derived {
                extent,
                const_dropped,
                nullable,
                stepped,
            } => Self::Derived {
                // Card SLOT-MOVE-AND-INTERIOR-BORROW (rule 12y): arithmetic on
                // a borrowed pointer stays inside the parent's object and keeps
                // the borrow; every other derivation becomes interior.
                extent: if extent == DerivedExtent::Borrowed {
                    DerivedExtent::Borrowed
                } else {
                    DerivedExtent::Interior
                },
                const_dropped,
                nullable,
                // A declared interior result stepped forward still lies after
                // its base's start; anything that may be at the start stays so.
                stepped: stepped.max(movement),
            },
            Self::Mixed => Self::Mixed,
        }
    }

    /// Join two paths' derivations. A definitely-null binding carries no
    /// relation, so it takes the other path's; otherwise equal derivations are
    /// kept, `const_dropped` and the relative `nullable` are joined by
    /// disjunction within one extent, and any other disagreement is `Mixed`.
    ///
    /// Card **W43-INDEX-TRAVERSAL** adds one join and keeps the rest: an
    /// identity and a *stepped* pointer into it join to a stepped pointer that
    /// may be anywhere in the object (`Any`), which is what a loop's header
    /// sees for `for (p = s; *p; p++)`. Two stepped pointers join to the
    /// larger movement. A stepped and an unstepped derivation, and an identity
    /// and an unstepped derivation, still join to `Mixed`.
    pub(super) fn join(one: &AbstractPointer, other: &AbstractPointer) -> Self {
        let definitely_null = |pointer: &AbstractPointer| {
            pointer.targets.is_empty() && !pointer.unknown && pointer.may_be_null
        };
        if definitely_null(other) {
            return one.derivation;
        }
        if definitely_null(one) {
            return other.derivation;
        }
        Self::join_derivations(one.derivation, other.derivation)
    }

    pub(super) fn join_derivations(one: Self, other: Self) -> Self {
        match (one, other) {
            (left, right) if left == right => left,
            (
                Self::Identity,
                Self::Derived {
                    extent: DerivedExtent::Interior,
                    const_dropped,
                    nullable,
                    stepped: Stepped::Forward | Stepped::Any,
                },
            )
            | (
                Self::Derived {
                    extent: DerivedExtent::Interior,
                    const_dropped,
                    nullable,
                    stepped: Stepped::Forward | Stepped::Any,
                },
                Self::Identity,
            ) => Self::Derived {
                extent: DerivedExtent::Interior,
                const_dropped,
                // The identity path carries no relative nullness of its own.
                nullable,
                stepped: Stepped::Any,
            },
            (
                Self::Derived {
                    extent,
                    const_dropped,
                    nullable,
                    stepped,
                },
                Self::Derived {
                    extent: other_extent,
                    const_dropped: other_dropped,
                    nullable: other_nullable,
                    stepped: other_stepped,
                },
            ) if extent == other_extent
                && ((stepped == Stepped::No) == (other_stepped == Stepped::No)) =>
            {
                Self::Derived {
                    extent,
                    const_dropped: const_dropped || other_dropped,
                    nullable: nullable || other_nullable,
                    stepped: stepped.max(other_stepped),
                }
            }
            _ => Self::Mixed,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct AbstractState {
    pub(super) pointers: BTreeMap<String, AbstractPointer>,
    pub(super) resources: BTreeMap<usize, u8>,
    pub(super) nullable_sites: BTreeSet<usize>,
    pub(super) conditional_replacements: BTreeMap<usize, BTreeSet<usize>>,
    pub(super) contained: BTreeMap<usize, BTreeSet<usize>>,
    /// O00 blocker B08: `owner site -> field name -> child sites` recorded by
    /// an admitted aggregate field store. Deliberately separate from
    /// `contained`: escaping the owner escapes its live linked children, while
    /// *releasing* the owner does not cascade, because a plain C field store
    /// carries no declared destructor obligation (premise P-B08-SHALLOW).
    pub(super) field_links: BTreeMap<usize, BTreeMap<String, BTreeSet<usize>>>,
    /// Must-held physical link values; explicit NULL differs from absent/unknown.
    pub(super) lookup_links: BTreeMap<(usize, String, String), Option<usize>>,
    /// Identity-refined lookup aliases still obey their parent's borrow lifetime.
    pub(super) lookup_aliases: BTreeSet<String>,
    /// Card **B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED** (rule 11c): the
    /// `(owner, field, child)` triples of `field_links` that may not hold on
    /// every path reaching here (linked on one side of a join). Always a
    /// subset of `field_links`; empty in every function whose joins meet no
    /// one-sided link, which keeps the join, and with it the work-list
    /// schedule, as it was there (constraint 6).
    pub(super) partial_links: BTreeMap<usize, BTreeMap<String, BTreeSet<usize>>>,
    /// Card **W44-CALL-RESULT-ONE-ARM-LINK**: the `(owner, field, child)`
    /// triples of `partial_links` where `child` is absent on every path that
    /// does not link it, so on every path where `child` exists the link holds.
    /// Always a subset of `partial_links` (and therefore of `field_links`);
    /// empty in every function with no one-arm conditional link.
    pub(super) conditional_links: BTreeMap<usize, BTreeMap<String, BTreeSet<usize>>>,
    /// Custody retained after a rejected effect; its residual is not a proven
    /// leak because the unmodeled action may have discharged it.
    pub(super) unresolved_effect_sites: BTreeSet<usize>,
    /// Card **NULLABLE-GUARDED-RELEASE** (rule 74c): the identities a refused
    /// release (a resource release whose contract effect was withheld) marked
    /// unresolved on some path reaching here. A subset of the markers' own
    /// provenance, joined by union like them; empty in every function with no
    /// refused release, which keeps the join, and with it the work-list
    /// schedule, as it was there (constraint 6).
    pub(super) refused_release_sites: BTreeSet<usize>,
    /// Card **UNRESOLVED-SITE-USE-AFTER-RELEASE-UNDECIDED**: identities that
    /// already carried an unresolved effect and were then ended by a direct
    /// release of that settled identity (not an owner's cascade). A subset of
    /// `unresolved_effect_sites`, joined by union; empty in every function
    /// where no unresolved site is directly released, keeping the work-list
    /// schedule (constraint 6) and rule 36b's default frames untouched.
    pub(super) directly_released_unresolved_sites: BTreeSet<usize>,
    /// Source lines where a resource release (`apply_resource_action(..., escape: false)`)
    /// emitted `UnknownAlias`. Joined by union (empty when no release-site alias
    /// refusal occurs, preserving work-list schedules everywhere else).
    pub(super) release_unknown_alias_lines: BTreeSet<usize>,
    /// Source lines where a transfer/escape/store site (`apply_resource_action(..., escape: true)`
    /// or `attach_contained_resource`) emitted `UnknownAlias` (C-01). Joined by union;
    /// empty when no transfer-site alias refusal occurs.
    pub(super) transfer_unknown_alias_lines: BTreeSet<usize>,
    pub(super) widened: bool,
    /// Variables whose alias target set exceeded `MAX_ALIAS_TARGETS` and was
    /// widened to Top (`targets = ∅, unknown = true`). Joined by union so a
    /// widened binding never re-accumulates targets and oscillates across loop
    /// joins.
    pub(super) widened_pointers: BTreeSet<String>,
    /// Card **RECORD-VALUE-NULL-MEMBER-DEREF**: member places (e.g. `p->q`)
    /// that some reaching path stored as NULL or possibly-null via an admitted
    /// `PointerStore`. Joined by union; empty in every function with no null
    /// member store, keeping the join and work-list schedule unchanged there.
    pub(super) null_member_places: BTreeSet<String>,
    /// Card **CUSTODY-BREAKAGE-OUT-PARAMETER-SINK**: pairs `(a, b)` (`a <= b`)
    /// of abstract sites that were simultaneously live on some reaching path
    /// (or `(a, a)` when `a` was re-acquired while already live). Recorded only
    /// when `track_co_live` is enabled (sanctioned out-slot analyses), keeping
    /// every unsanctioned analysis's join and work-list schedule unchanged.
    pub(super) co_live: BTreeSet<(usize, usize)>,
    pub(super) track_co_live: bool,
    /// Whether some instruction on *this* path was refused or reported an
    /// unresolved effect (O04). It is the per-path counterpart of the
    /// function-wide `Unknown` status: a path carrying it can support no
    /// custody claim at the exits it reaches. Joined by disjunction, so it is
    /// monotone and the work list still terminates.
    pub(super) unmodeled: bool,
    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: the element ranges of every
    /// array site an element operation touched. A site absent here was never
    /// stored into, so all its elements are unfilled. Empty in every function
    /// that lowers no element operation, which keeps the join, and with it
    /// the work-list schedule, exactly as it was there (constraint 6).
    pub(super) collections:
        BTreeMap<crate::indexed_collection::CollectionOwner, crate::indexed_collection::Collection>,
    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: `name < bound` facts a
    /// counted loop's body edge established, dropped when either name is
    /// written. Recorded only while some collection exists.
    pub(super) index_bounds: BTreeMap<String, BTreeSet<crate::indexed_collection::Term>>,
    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: bound names whose clamped
    /// value `max(0, name)` is zero — a counted loop left with its index still
    /// zero, so it ran no iteration. Dropped when the name is written.
    pub(super) clamped_zero: BTreeSet<String>,
    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: the collection names
    /// (indices, bounds, counters) this path binds to zero, kept by the
    /// collection rules themselves so that a vacuous path cannot weaken them.
    pub(super) index_zero: BTreeSet<String>,
    /// Card **W43-COLLECTION-LOOP-SHAPES**: counted `while` loop indices that
    /// were provably zero at their loop entry gate (`CountedLoopEntry`), kept
    /// across `CountedLoopStep` and cleared on loop exit or non-step writes.
    pub(super) counted_entry_zero: BTreeSet<String>,
    /// Card **W43-COLLECTION-LOOP-SHAPES**: scalar equalities `name == bound`
    /// established at counted-loop exit or decrementing-sweep entry.
    pub(super) index_eq: BTreeMap<String, crate::indexed_collection::Term>,
    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: no execution reaches here for
    /// the collection facts — a counted loop's body edge whose bound is zero
    /// when clamped, which its never-negative index cannot be below. The
    /// collection part of this state claims nothing and joins as the
    /// identity; the edge, and every other map on it, is kept.
    pub(super) collection_vacuous: bool,
    /// Card **W45-FB-RETRY-LIFETIME**: the sites this path published into a
    /// caller's container ([`container_publication`]). Joined by intersection,
    /// so a site is published only when every arriving path published it.
    /// Empty in every function that calls no declared publication, which keeps
    /// the join, and with it the work-list schedule, as it was (constraint 6).
    pub(super) published: BTreeSet<usize>,
    /// Card **FBA-4** (`LERI-PUBLISHED-ARM-LINK-MEMBER`, gateway rule 34/46):
    /// the link member each published site was linked through on every
    /// arriving path (`mk_list_add(&x->M, ...)` → `(site, M)`). Joined by
    /// intersection; empty in every function that calls no declared
    /// publication, which keeps the join as it was.
    pub(super) published_members: BTreeMap<usize, String>,
    /// Card **FORGET-PUBLISHED-STALE-MARK** (gateway rule 43): the sites some
    /// arriving path published ([`forget_published_route`]), a superset of
    /// `published`. Joined by union; empty in every function that calls no
    /// declared publication.
    pub(super) published_may: BTreeSet<usize>,
    /// Card **FORGET-MARK-BORROWED-USE** (gateway rule 43): the identities a
    /// clause's forget withdrew on some arriving path, with the clauses
    /// ([`forget_marked_use_route`]). Joined by union; empty in every
    /// function that applies no `ElementsReleased` clause.
    pub(super) forget_marked: BTreeMap<usize, forget_marked_use_route::Clauses>,
    /// Card **CG25-RESOURCE-KINDS** (rule 11v): `status name -> (site,
    /// storage)` for an in-place initialiser whose status the name still
    /// holds. Joined by intersection; empty in every function that calls no
    /// declared in-place initialiser, which keeps the join as it was.
    pub(super) status_witnesses: BTreeMap<String, (usize, String)>,
    /// Card **CALLEE-RETENTION-CLASS1** (rule 12t): what a holder retains on
    /// this path ([`retained_by_route`]). Joined by union, so a retention one
    /// arriving path recorded is kept. Empty in every function that calls no
    /// retaining callee, which keeps the join as it was.
    pub(super) retained: BTreeSet<(crate::retained_by::HeldObject, crate::retained_by::HeldBy)>,
    /// Card **RETENTION-UNMATCHED-REMOVAL-POISONS** (rule 12t): the records
    /// of `retained` a removal through another or an undecided holder
    /// poisoned ([`crate::retained_by::remove`]); a poisoned record ends only
    /// when its holder ends. Joined by union, so a record poisoned on one
    /// arriving path stays poisoned. Empty in every function that calls no
    /// removal, which keeps the join as it was.
    pub(super) poisoned: BTreeSet<crate::retained_by::Record>,
    pub(super) forwarded_lifetimes:
        BTreeMap<crate::retained_by::Record, crate::loop_lifetime_summary::ForwardedLifetime>,
    /// Card **SLOT-MOVE-AND-INTERIOR-BORROW** (rules 12x, 12y): names whose
    /// value a slot move or a borrow's end invalidated; a read refuses.
    /// Joined by union; empty in every function that calls no slot-moving or
    /// borrowed-result callee, which keeps the join as it was.
    pub(super) invalidated: BTreeMap<String, slot_move_route::Invalid>,
    /// Card **SLOT-MOVE-AND-INTERIOR-BORROW** (rule 12y): the borrowed results
    /// each name holds. Joined by union.
    pub(super) borrows: BTreeMap<String, BTreeSet<slot_move_route::Borrow>>,
    /// Card **REFCOUNT-RESOURCE-KIND** (rule 13b): the reference families
    /// this path holds, by site, with their counts. Joined by site, a count
    /// the arriving paths disagree on becoming undecided. Empty in every
    /// function that calls no keep, which keeps the join as it was.
    pub(super) references: BTreeMap<usize, crate::reference_count::Family>,
    /// Card **CG22-CALLBACK-REGISTRY-CONTRACT** (rules 13w, 13x): the
    /// registrations in force on this path, by holder. A registration not
    /// made alike on every arriving path joins to undecided. Empty in every
    /// function that calls no registering callee, which keeps the join as it
    /// was.
    pub(super) registries: BTreeMap<callback_route::RegistryKey, callback_route::Registration>,
    /// Frame-interior custody (`QCore.FrameInteriorCustody`): abstract custody
    /// state of each stack-local frame container's interior owned member.
    pub(super) interior_limited: BTreeMap<(String, String), InteriorState>,
    /// Frame-interior `(container, member)` entries handed on by a refused
    /// (`Unsupported`) statement (e.g. `*out_buf = sbuf.data;`). Joined by
    /// union; skipped by `report_interior_exit` so an `Unknown` refusal is not
    /// promoted into a false-positive `Leak` (`Unsafe`).
    pub(super) unresolved_interior: BTreeSet<(String, String)>,
    /// Destination place (e.g. `"*out_buf"`) that received a `FrameInteriorMoveOut`
    /// for each `(container, member)`. When a subsequent statement overwrites or
    /// passes that destination to a refused call, the key is added to
    /// `unresolved_interior` so a later `destroy` does not falsely accuse
    /// `DoubleRelease`. Joined by union (keeps destination on any path).
    pub(super) moved_out_dest: BTreeMap<(String, String), String>,
    /// Frame-interior `(container, member)` entries whose `MovedOut`
    /// destination was subsequently overwritten or handed to a refused call.
    /// Checked by `apply_interior_release` to avoid false `DoubleRelease`
    /// while preserving real `DoubleRelease` when the destination is untouched.
    pub(super) retracted_interior: BTreeSet<(String, String)>,
    /// Non-address-taken, non-volatile automatic scalar variables currently
    /// known to hold a non-zero constant (e.g. `log_key_found = FLB_TRUE;`).
    /// Joined by intersection.
    pub(super) nonzero_scalars: BTreeSet<String>,
    /// Subset of `nonzero_scalars` known to hold the exact constant `1`
    /// (e.g. `extra_keys = FLB_TRUE;`). Joined by intersection.
    pub(super) const_one_scalars: BTreeSet<String>,
    /// For each live site `S`, the set of non-address-taken, non-volatile
    /// automatic scalar flags guaranteed to be non-zero on every path where
    /// `S` is live (invariant: `S live ⇒ flag != 0`). Joined by intersection
    /// across paths where `S` is live, and preserved when `S` is absent on the
    /// other side of a join (e.g. loop exit after `break`).
    pub(super) site_nonzero_flags: BTreeMap<usize, BTreeSet<String>>,
    /// For each live frame-interior `(container, member)`, scalar flags
    /// guaranteed non-zero on every path where it is `InteriorState::Live`.
    pub(super) interior_nonzero_flags: BTreeMap<(String, String), BTreeSet<String>>,
    /// For each live frame-interior `(container, member)`, scalar flags
    /// guaranteed equal to `1` on every path where it is `InteriorState::Live`.
    pub(super) interior_const_one_flags: BTreeMap<(String, String), BTreeSet<String>>,
    /// Frame container retained in a frame callback registry holder (e.g.
    /// `msgpack_packer_init(&mp_pck, &mp_sbuf, msgpack_sbuffer_write)` records
    /// `RegistryKey::Frame("mp_pck") -> "mp_sbuf"`).
    pub(super) registry_retained_frame: BTreeMap<callback_route::RegistryKey, String>,
    /// Card **OP-CONSTRUCTOR-DECLARATIONS** (rules 12o, 13w, 14e): the
    /// states a constructor stated of a tracked result, by site and member.
    /// A state not held alike on every arriving path is undecided (dropped).
    /// Empty in every function that calls no constructor with a stated
    /// state, which keeps the join as it was.
    pub(super) constructed: super::held_states::HeldStates,
    /// Card **FB-TEARDOWN-DESTROY-DECLARATIONS** (rule 30 at a direct call):
    /// the sites a direct call took through a path it leaves `#stale` (the
    /// member still designates them); a later release or hand-off of one
    /// refuses as a double release. Joined by union; empty in every function
    /// that calls no such declaration, which keeps the join as it was.
    pub(super) member_path_taken: BTreeSet<usize>,
    /// Card **LIST-ENTRY-RELEASE-IDENTITY** (gateway rule 43): the sites this
    /// body unlinked on some arriving path (a restored publication, a foreign
    /// element, an element destroyer's held object). Joined by union; an
    /// element destroyer never takes a held object a second unlink would
    /// reach. Empty in every function with no unlink.
    pub(super) unlinked: BTreeSet<usize>,
    /// Card **LERI-HELD-AND-LINK-MEMBER-PREMISES** (gateway rule 46): the
    /// `(site, member)` link records this body initialised itself (a rule 36b
    /// self-initialisation covering both link fields) and no later statement
    /// may have written ([`container_publication::link_member::retain`]).
    /// Joined by intersection; empty in every function with no such
    /// initialisation, which keeps the join as it was.
    pub(super) link_ready: BTreeSet<(usize, String)>,
    /// Card **FB-RETRY-OR6-ELEMENT-IDENTITY** (gateway rule 91): the link
    /// records a formal's entry carries from its caller (its contract's
    /// `resource_unpublished(p, MEMBER)`), `Ready` until a statement may
    /// write the object, `Spent` once a destroyer took it on that record
    /// ([`container_publication::carried_link`]). Joined by equality; empty
    /// in every function whose contract carries none.
    pub(super) carried_links: BTreeMap<usize, container_publication::carried_link::CarriedLink>,
    /// Card **MK-EVENT-DESCRIPTOR-QUANT** (rule 38): the descriptor cells of
    /// this path. Empty in every function that calls no declaration with a
    /// cell state, which keeps the join as it was.
    pub(super) cells: rule_38_descriptor_cells::Cells<rule_38_descriptor_cells::cells::Key>,
    /// Card **MK-EVENT-DESCRIPTOR-QUANT** (rule 38): a plain name holding a
    /// cell-creating call's result, with the identities it witnesses and the
    /// creation's class. Joined by intersection.
    pub(super) cell_witnesses: BTreeMap<String, super::descriptor_cells_route::CellWitness>,
    /// Return-code-conditioned derived-out nullness witnesses
    /// (`resource_out_derived_nonnull_on_return`): maps the call's return
    /// destination variable to `(slot_name, nonnull_guard)`. Joined by
    /// intersection.
    pub(super) derived_out_witnesses:
        BTreeMap<String, (String, qcore_schemas::relational_post::ReturnRelation)>,
    /// Card **MK-EVENT-CELL-CROSS-FUNCTION** (rule 38c): the facts of the
    /// records with a declared cell protocol this path read. Empty in every
    /// environment that declares no protocol, which keeps the join as it was.
    /// Card **CELL-PROTOCOL-PER-END-GUARDS** (rule 38f): one fact per guard
    /// of a record.
    pub(super) cell_protocols:
        BTreeMap<super::descriptor_cells_route::FactKey, super::descriptor_cells_route::HostedFact>,
    /// Card **NEW-RECORD-CELL-GUARD-NOT-CHECKED** (rule 38c): tracked sites
    /// born from an untyped allocator into a non-record local (`void *p =
    /// malloc(...)`) in a function returning a protocol record, mapping
    /// `site -> zeroed`. Empty when `cfg.new_record_guards.untyped_births` is
    /// empty.
    pub(super) raw_record_sites: BTreeMap<usize, bool>,
    /// Card **UNTRACKED-BASE-NULL-JOIN-DISCHARGE** (rule 83): the names some
    /// reaching path bound to the null constant since their last rebinding
    /// ([`null_join_route`]). Joined by union; rule 14n never premises them.
    pub(super) null_on_path: BTreeSet<String>,
    /// Card **NULL-JOIN-CORRELATED-GUARD**: `(var, guard)` pairs where every
    /// reaching path establishes `guard != NULL ==> var != NULL` (copied from
    /// `guard`, already proved non-null, or definitely null while `guard` is
    /// known null). Narrowed on a non-null test of `guard` ([`null_join_route`]).
    pub(super) null_correlated: BTreeSet<(String, String)>,
    /// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: value guards (`map->type == K`
    /// or `var == K`) known to hold on every path reaching here. Joined by
    /// intersection; cleared on writes to the guard's base or field.
    pub(super) active_value_guards: BTreeSet<ValueGuardKey>,
    /// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: value guards known NOT to
    /// hold on every path reaching here. Joined by intersection; cleared on
    /// writes to the guard's base or field.
    pub(super) negated_value_guards: BTreeSet<ValueGuardKey>,
    /// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: `(var, guard)` pairs where
    /// every reaching path either loaded `var` as a target-free pointer under
    /// `guard`, proved `var` non-null, or held `var` definitely null while
    /// `guard` was known false.
    pub(super) value_guard_correlated: BTreeSet<(String, ValueGuardKey)>,
    /// Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: `(var, guard)` pairs whose
    /// `null_on_path` mark was cleared upon entering `guard`'s true edge. If
    /// `guard` or `var` is written inside the guarded region (including a loop
    /// body), `var` is re-inserted into `null_on_path` fail-closed.
    pub(super) guard_cleared_null: BTreeSet<(String, ValueGuardKey)>,
    /// Card **R130-CFL-ARENA-EXT** (rule 111): the sites an owned-unless call
    /// produced whose arena arm may hold, with the arms in force
    /// ([`super::owned_unless`]). Joined by union; empty in every function
    /// that calls no owned-unless declaration, which keeps the join as it was.
    pub(super) owned_unless: BTreeMap<usize, super::owned_unless::Arm>,
    /// Binding-status correlation ([`released_binding_route`]): `(var, site)`
    /// pairs where some reaching path bound `var` to `site` (or `unknown`)
    /// while `site` carried `RELEASED`. Joined by union.
    pub(super) released_bindings: BTreeSet<(String, usize)>,
    /// Card LOOP-NULL-STORE-ESCAPE: binding-status correlation
    /// ([`released_binding_route`]) for `ESCAPED` sites: `(var, site)` pairs
    /// where some reaching path bound `var` to `site` (or `unknown`) while
    /// `site` carried `ESCAPED`. Joined by union.
    pub(super) escaped_bindings: BTreeSet<(String, usize)>,
    /// Card U3 (§C04.24): untracked pointer names guarded non-null (`p != NULL`)
    /// on every path reaching here. Joined by intersection; cleared on rebind.
    pub(super) guarded_nonnull: BTreeSet<String>,
    /// Card U3 (§C04.24): untracked pointer names guarded null (`p == NULL`) on
    /// every path reaching here. Joined by intersection; cleared on rebind.
    pub(super) guarded_null: BTreeSet<String>,
    /// Card U3 (§C04.24): variable names holding an arena-borrowed handle
    /// returned by `resource_return_arena_or_owned` on a proven non-null arena,
    /// mapped to the acquisition line. Joined by union; releasing one emits
    /// `InvalidRelease` (`Unsafe`).
    pub(super) arena_borrowed: BTreeMap<String, usize>,
    /// Card U5 (§C04.26, `QCore.MemberSlotOutParam`): custody state of struct
    /// member slots `(obj_key, field)` populated by `resource_member_out`.
    pub(super) member_slot_states:
        BTreeMap<(String, String), crate::member_slot_out::MemberSlotState>,
    /// Card U5 (§C04.26): acquisition line of the first `resource_member_out`
    /// write into `(obj_key, field)`, used when reporting `OverwriteLeak`.
    pub(super) member_slot_acq_lines: BTreeMap<(String, String), usize>,
    /// Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`): pending
    /// conditional ownership transfers awaiting a nullness test on the pointer
    /// return value. Joined by union; empty in functions without handoff calls.
    pub(super) pending_ptr_handoffs: BTreeSet<PendingPtrHandoff>,
    /// Card V1 (§C04.29, `QCore.EventLoopConcurrency`): per-owner abstract
    /// event-loop registration state (`site -> OwnerEventReg`). Absent means
    /// `OwnerEventReg::Unregistered`. Differing states across CFG edges join
    /// to `OwnerEventReg::Unknown`.
    pub(super) event_registrations: BTreeMap<usize, OwnerEventReg>,
    /// Card V1 (§C04.29, `QCore.EventLoopConcurrency`): per-loop bounded seat
    /// budget (`loop_key -> BoundedLoopSeats`, default 256 seats).
    pub(super) event_loop_seats:
        BTreeMap<String, qcore_contract::event_loop_concurrency::BoundedLoopSeats>,
    /// Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`): pending
    /// return-correlated out-parameter allocations awaiting a return-code test
    /// on `result_var`. Joined by union; empty in functions without
    /// `callback_return_outs` calls.
    pub(super) pending_callback_return_outs: BTreeSet<PendingCallbackReturnOut>,
    /// Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`): pending
    /// return-correlated conditional releases awaiting a return-code test on
    /// `result_var`. Joined by union; empty in functions without
    /// `conditional_releases` calls.
    pub(super) pending_conditional_releases: BTreeSet<PendingConditionalRelease>,
    /// Card U13 / AA1 (§C04.15.2 / §C04.33, `QCore.MultiParentBorrow`):
    /// variable names holding a non-owning borrowed view returned by
    /// `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`.
    /// Joined by union; releasing one directly emits `InvalidRelease`
    /// (`Unsafe`), and using one after ANY candidate parent is released emits
    /// `UseAfterRelease` (`Unsafe`).
    pub(super) multi_parent_borrows: BTreeMap<String, MultiParentBorrowBinding>,
}

/// Card U13 / AA1 (§C04.15.2 / §C04.33, `QCore.MultiParentBorrow`): tracked
/// binding for a multi-parent borrowed view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MultiParentBorrowBinding {
    pub(super) parent_sites: BTreeSet<usize>,
    pub(super) has_unknown_parent: bool,
    pub(super) acq_line: usize,
    pub(super) nullable: bool,
}

/// Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`): one pending
/// return-correlated conditional release of `param_site` correlated with the
/// integer return variable `result_var`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PendingConditionalRelease {
    pub(super) result_var: String,
    pub(super) param_site: usize,
    pub(super) return_relation: qcore_schemas::relational_post::ReturnRelation,
    pub(super) nullable: bool,
    pub(super) call_line: usize,
    pub(super) called: String,
}

/// Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`): one pending
/// conditional out-parameter allocation of `out_slot` (at pre-allocated `site`)
/// correlated with the integer return variable `result_var`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PendingCallbackReturnOut {
    pub(super) result_var: String,
    pub(super) out_slot: String,
    pub(super) out_param: usize,
    pub(super) site: usize,
    pub(super) return_relation: qcore_schemas::relational_post::ReturnRelation,
    pub(super) nullable: bool,
    pub(super) call_line: usize,
    pub(super) called: String,
}

/// Card V1 (§C04.29, `QCore.EventLoopConcurrency`): per-owner abstract
/// event-loop registration state tracked on `AbstractState`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum OwnerEventReg {
    /// Owner's embedded event is not registered with any event loop.
    Unregistered,
    /// Owner's embedded event is registered with the identified event loop.
    Registered(String),
    /// Registration state is unknown (e.g., joined across differing branches
    /// or after a refused transition).
    Unknown,
}

/// Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`): one pending
/// conditional ownership handoff of `param_site` correlated with the pointer
/// return value (`result_var` / `result_site`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PendingPtrHandoff {
    pub(super) result_var: String,
    pub(super) result_site: Option<usize>,
    pub(super) param_site: usize,
    pub(super) call_line: usize,
    pub(super) called: String,
}

/// The scalar facts one abstract state proves: a name bound to the null
/// constant (the lowering of `i = 0`) is zero, and a counted loop's body edge
/// bounds its index.
impl crate::indexed_collection::Scalars for AbstractState {
    fn is_zero(&self, name: &str) -> bool {
        self.index_zero.contains(name)
    }

    fn clamped_zero(&self, name: &str) -> bool {
        self.clamped_zero.contains(name)
    }

    fn upper_bounds(&self, name: &str) -> Vec<crate::indexed_collection::Term> {
        self.index_bounds
            .get(name)
            .map(|bounds| bounds.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn equal_to(&self, name: &str) -> Option<crate::indexed_collection::Term> {
        self.index_eq.get(name).cloned()
    }
}

pub(super) const MAX_ALIAS_TARGETS: usize = 8;

impl AbstractState {
    /// [`Self::join_with_options`] outside a sanctioned out-slot analysis.
    #[cfg(test)]
    pub(super) fn join(&mut self, incoming: &Self, scalars: &BTreeSet<String>) -> bool {
        self.join_with_options(incoming, scalars, &BTreeSet::new(), false)
    }

    /// Forget the guard facts of C04.24 ([`Self::guarded_nonnull`],
    /// [`Self::guarded_null`]). They are branch facts about untracked names,
    /// not custody relations, and they only ever decide an arena actual's
    /// nullness: without them that decision refuses (`Unknown`), so
    /// forgetting is always conservative. [`Self::arena_borrowed`] is a
    /// custody relation and stays.
    pub(super) fn forget_guard_facts(&mut self) {
        self.guarded_nonnull.clear();
        self.guarded_null.clear();
        self.null_correlated.clear();
        for (var, _) in std::mem::take(&mut self.guard_cleared_null) {
            if self.pointers.contains_key(&var) {
                self.null_on_path.insert(var);
            }
        }
        self.active_value_guards.clear();
        self.negated_value_guards.clear();
        self.value_guard_correlated.clear();
    }

    /// Join an incoming edge's state into this one; returns whether anything
    /// changed.
    ///
    /// Card **W43-INDEX-TRAVERSAL**: `scalars` are the function's declared
    /// scalar names ([`TraversalNames::scalars`]). A declared scalar's binding
    /// carries at most a branch fact and never a custody claim, so when one
    /// path has no binding for it and the other a binding with no target, the
    /// join has no fact either — the absent binding, which admits both branches
    /// of a later test and escapes nothing — rather than the unknown, possibly
    /// null *pointer* the generic arm makes of it. A scalar binding that does
    /// carry a target (a descriptor a contracted call produced) keeps the
    /// generic arm.
    ///
    /// Card **W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE**: `descriptor_names`
    /// are the custody-carrying integer names ([`TraversalNames::descriptor_names`]).
    /// Any name in `descriptor_names` is excluded from the scalar-fact join
    /// even when its binding carries no target on one path, so a descriptor
    /// variable joined with a target-free path keeps the generic arm.
    ///
    /// `allow_mutually_exclusive_out_join` is
    /// [`widened_out_slot::join_edge`]'s: every analysis joins through it.
    pub(super) fn join_with_options(
        &mut self,
        incoming: &Self,
        scalars: &BTreeSet<String>,
        descriptor_names: &BTreeSet<String>,
        allow_mutually_exclusive_out_join: bool,
    ) -> bool {
        let before = self.clone();
        self.track_co_live |= incoming.track_co_live;
        self.co_live.extend(incoming.co_live.iter().copied());
        self.widened_pointers
            .extend(incoming.widened_pointers.iter().cloned());
        self.null_member_places
            .extend(incoming.null_member_places.iter().cloned());
        let variables = self
            .pointers
            .keys()
            .chain(incoming.pointers.keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        for variable in variables {
            let one_sided_scalar_fact = scalars.contains(&variable)
                && !descriptor_names.contains(&variable)
                && match (
                    self.pointers.get(&variable),
                    incoming.pointers.get(&variable),
                ) {
                    (Some(pointer), None) | (None, Some(pointer)) => pointer.targets.is_empty(),
                    _ => false,
                };
            if one_sided_scalar_fact {
                self.pointers.remove(&variable);
                continue;
            }
            let already_widened = self.widened_pointers.contains(&variable);
            match (
                self.pointers.get(&variable).cloned(),
                incoming.pointers.get(&variable),
            ) {
                (Some(mut current), Some(other)) => {
                    current.derivation = Derivation::join(&current, other);
                    if already_widened {
                        current.targets.clear();
                        current.unknown = true;
                    } else {
                        current.targets.extend(other.targets.iter().copied());
                        current.unknown |= other.unknown;
                        if current.targets.len() > MAX_ALIAS_TARGETS
                            && (!allow_mutually_exclusive_out_join
                                || !widened_out_slot::can_defer_widening(&current, &self.co_live))
                        {
                            current.targets.clear();
                            current.unknown = true;
                            self.widened = true;
                            self.widened_pointers.insert(variable.clone());
                        }
                    }
                    current.may_be_null |= other.may_be_null;
                    self.pointers.insert(variable, current);
                }
                (Some(mut current), None) => {
                    if already_widened {
                        current.targets.clear();
                    }
                    current.unknown = true;
                    current.may_be_null = true;
                    self.pointers.insert(variable, current);
                }
                (None, Some(other)) => {
                    let mut joined = other.clone();
                    if already_widened {
                        joined.targets.clear();
                    }
                    joined.unknown = true;
                    joined.may_be_null = true;
                    self.pointers.insert(variable, joined);
                }
                (None, None) => {}
            }
        }
        for (&site, &status) in &incoming.resources {
            self.resources
                .entry(site)
                .and_modify(|current| *current |= status)
                .or_insert(status);
        }
        self.nullable_sites
            .extend(incoming.nullable_sites.iter().copied());
        self.unresolved_effect_sites
            .extend(incoming.unresolved_effect_sites.iter().copied());
        self.refused_release_sites
            .extend(incoming.refused_release_sites.iter().copied());
        self.directly_released_unresolved_sites
            .extend(incoming.directly_released_unresolved_sites.iter().copied());
        self.release_unknown_alias_lines
            .extend(incoming.release_unknown_alias_lines.iter().copied());
        self.transfer_unknown_alias_lines
            .extend(incoming.transfer_unknown_alias_lines.iter().copied());
        for pointer in self.pointers.values() {
            // Card W43-LIBC-RESULT-ALIAS: a derived pointer's nullness is its
            // own (`strchr` returns NULL for a live base), never its base's.
            if pointer.may_be_null && !matches!(pointer.derivation, Derivation::Derived { .. }) {
                self.nullable_sites.extend(pointer.targets.iter().copied());
            }
        }
        for (&site, replaced) in &incoming.conditional_replacements {
            self.conditional_replacements
                .entry(site)
                .or_default()
                .extend(replaced.iter().copied());
        }
        for (&owner, children) in &incoming.contained {
            self.contained
                .entry(owner)
                .or_default()
                .extend(children.iter().copied());
        }
        self.lookup_links
            .retain(|key, value| incoming.lookup_links.get(key) == Some(value));
        self.lookup_aliases
            .extend(incoming.lookup_aliases.iter().cloned());
        self.join_field_links(&before.resources, incoming);
        container_publication::join(&mut self.published, &incoming.published);
        container_publication::join_members(
            &mut self.published_members,
            &incoming.published_members,
        );
        forget_published_route::join(&mut self.published_may, &incoming.published_may);
        // Card FORGET-MARK-BORROWED-USE: the forget marks, by union.
        forget_marked_use_route::join(&mut self.forget_marked, &incoming.forget_marked);
        in_place_custody::join_witnesses(&mut self.status_witnesses, &incoming.status_witnesses);
        self.retained.extend(incoming.retained.iter().cloned());
        self.poisoned.extend(incoming.poisoned.iter().cloned());
        self.forwarded_lifetimes.clear();
        for record in &self.retained {
            let left = before.forwarded_lifetimes.get(record);
            let right = incoming.forwarded_lifetimes.get(record);
            let proof = match (
                before.retained.contains(record),
                incoming.retained.contains(record),
            ) {
                (true, true) => left.filter(|proof| Some(*proof) == right),
                (true, false) => left,
                (false, true) => right,
                (false, false) => None,
            };
            if let Some(proof) = proof {
                self.forwarded_lifetimes
                    .insert(record.clone(), proof.clone());
            }
        }
        slot_move_route::join(self, incoming);
        reference_route::join(self, incoming);
        callback_route::join(&mut self.registries, &incoming.registries);
        self.constructed.join(&incoming.constructed);
        self.member_path_taken
            .extend(incoming.member_path_taken.iter().copied());
        self.unlinked.extend(incoming.unlinked.iter().copied());
        self.link_ready
            .retain(|fact| incoming.link_ready.contains(fact));
        container_publication::carried_link::join(&mut self.carried_links, &incoming.carried_links);
        // Card MK-EVENT-CELL-CROSS-FUNCTION (rule 38c), read against each
        // side's own table before the tables join (rule 38), which card
        // CELL-PROTOCOL-PER-END-GUARDS (rule 38f) does in the same hook.
        super::descriptor_cells_route::join_cells(self, incoming);
        super::descriptor_cells_route::join_witnesses(
            &mut self.cell_witnesses,
            &incoming.cell_witnesses,
        );
        for (&site, &rhs) in &incoming.raw_record_sites {
            self.raw_record_sites
                .entry(site)
                .and_modify(|lhs| *lhs &= rhs)
                .or_insert(rhs);
        }
        self.derived_out_witnesses
            .retain(|k, v| incoming.derived_out_witnesses.get(k) == Some(v));
        for (key, &rhs) in &incoming.interior_limited {
            self.interior_limited
                .entry(key.clone())
                .and_modify(|lhs| *lhs = lhs.join(rhs))
                .or_insert(rhs);
        }
        self.unresolved_interior
            .extend(incoming.unresolved_interior.iter().cloned());
        for (key, dest) in &incoming.moved_out_dest {
            self.moved_out_dest
                .entry(key.clone())
                .or_insert_with(|| dest.clone());
        }
        self.retracted_interior
            .extend(incoming.retracted_interior.iter().cloned());
        self.nonzero_scalars
            .retain(|flag| incoming.nonzero_scalars.contains(flag));
        self.const_one_scalars
            .retain(|flag| incoming.const_one_scalars.contains(flag));
        self.guarded_nonnull
            .retain(|name| incoming.guarded_nonnull.contains(name));
        self.guarded_null
            .retain(|name| incoming.guarded_null.contains(name));
        for (name, &acq_line) in &incoming.arena_borrowed {
            self.arena_borrowed.entry(name.clone()).or_insert(acq_line);
        }
        for (name, incoming_binding) in &incoming.multi_parent_borrows {
            self.multi_parent_borrows
                .entry(name.clone())
                .and_modify(|existing| {
                    existing
                        .parent_sites
                        .extend(incoming_binding.parent_sites.iter().copied());
                    existing.has_unknown_parent |= incoming_binding.has_unknown_parent;
                    existing.nullable |= incoming_binding.nullable;
                })
                .or_insert_with(|| incoming_binding.clone());
        }
        if !self.member_slot_states.is_empty() || !incoming.member_slot_states.is_empty() {
            use crate::member_slot_out::MemberSlotState;
            let keys: BTreeSet<(String, String)> = self
                .member_slot_states
                .keys()
                .chain(incoming.member_slot_states.keys())
                .cloned()
                .collect();
            for key in keys {
                let lhs = self
                    .member_slot_states
                    .get(&key)
                    .copied()
                    .unwrap_or(MemberSlotState::Uninit);
                let rhs = incoming
                    .member_slot_states
                    .get(&key)
                    .copied()
                    .unwrap_or(MemberSlotState::Uninit);
                let joined = match (lhs, rhs) {
                    (MemberSlotState::Uninit, MemberSlotState::Uninit) => MemberSlotState::Uninit,
                    (MemberSlotState::Null, MemberSlotState::Null) => MemberSlotState::Null,
                    (MemberSlotState::Uninit, MemberSlotState::Null)
                    | (MemberSlotState::Null, MemberSlotState::Uninit) => MemberSlotState::Uninit,
                    (MemberSlotState::Owned, MemberSlotState::Owned) => MemberSlotState::Owned,
                    _ => MemberSlotState::Unknown,
                };
                self.member_slot_states.insert(key, joined);
            }
            for (key, &line) in &incoming.member_slot_acq_lines {
                self.member_slot_acq_lines
                    .entry(key.clone())
                    .or_insert(line);
            }
        }
        self.pending_ptr_handoffs
            .extend(incoming.pending_ptr_handoffs.iter().cloned());
        self.pending_callback_return_outs
            .extend(incoming.pending_callback_return_outs.iter().cloned());
        self.pending_conditional_releases
            .extend(incoming.pending_conditional_releases.iter().cloned());
        if !self.event_registrations.is_empty() || !incoming.event_registrations.is_empty() {
            let sites: BTreeSet<usize> = self
                .event_registrations
                .keys()
                .chain(incoming.event_registrations.keys())
                .copied()
                .collect();
            for site in sites {
                let lhs = self
                    .event_registrations
                    .get(&site)
                    .cloned()
                    .unwrap_or(OwnerEventReg::Unregistered);
                let rhs = incoming
                    .event_registrations
                    .get(&site)
                    .cloned()
                    .unwrap_or(OwnerEventReg::Unregistered);
                let joined = if lhs == rhs {
                    lhs
                } else {
                    OwnerEventReg::Unknown
                };
                if joined == OwnerEventReg::Unregistered {
                    self.event_registrations.remove(&site);
                } else {
                    self.event_registrations.insert(site, joined);
                }
            }
        }
        for (loop_key, inc_seats) in &incoming.event_loop_seats {
            self.event_loop_seats
                .entry(loop_key.clone())
                .and_modify(|seats| {
                    seats.capacity = seats.capacity.min(inc_seats.capacity);
                    seats.occupied_seats = seats.occupied_seats.max(inc_seats.occupied_seats);
                })
                .or_insert(*inc_seats);
        }
        for (&site, flags) in &mut self.site_nonzero_flags {
            if incoming
                .resources
                .get(&site)
                .is_some_and(|&status| status & LIVE != 0)
            {
                match incoming.site_nonzero_flags.get(&site) {
                    Some(inc_flags) => flags.retain(|flag| inc_flags.contains(flag)),
                    None => flags.clear(),
                }
            }
        }
        for (&site, inc_flags) in &incoming.site_nonzero_flags {
            if !before
                .resources
                .get(&site)
                .is_some_and(|&status| status & LIVE != 0)
                && incoming
                    .resources
                    .get(&site)
                    .is_some_and(|&status| status & LIVE != 0)
            {
                self.site_nonzero_flags.insert(site, inc_flags.clone());
            }
        }
        self.site_nonzero_flags.retain(|site, flags| {
            !flags.is_empty()
                && self
                    .resources
                    .get(site)
                    .is_some_and(|&status| status & LIVE != 0)
        });
        let join_interior_flags =
            |current: &mut BTreeMap<(String, String), BTreeSet<String>>,
             incoming_map: &BTreeMap<(String, String), BTreeSet<String>>| {
                for (key, flags) in current.iter_mut() {
                    if matches!(
                        incoming.interior_limited.get(key),
                        Some(InteriorState::Live { .. })
                    ) {
                        match incoming_map.get(key) {
                            Some(inc_flags) => flags.retain(|flag| inc_flags.contains(flag)),
                            None => flags.clear(),
                        }
                    }
                }
                for (key, inc_flags) in incoming_map {
                    if !matches!(
                        before.interior_limited.get(key),
                        Some(InteriorState::Live { .. })
                    ) && matches!(
                        incoming.interior_limited.get(key),
                        Some(InteriorState::Live { .. })
                    ) {
                        current.insert(key.clone(), inc_flags.clone());
                    }
                }
                current.retain(|key, flags| {
                    !flags.is_empty()
                        && matches!(
                            self.interior_limited.get(key),
                            Some(InteriorState::Live { .. })
                        )
                });
            };
        join_interior_flags(
            &mut self.interior_nonzero_flags,
            &incoming.interior_nonzero_flags,
        );
        join_interior_flags(
            &mut self.interior_const_one_flags,
            &incoming.interior_const_one_flags,
        );
        self.registry_retained_frame
            .retain(|k, v| incoming.registry_retained_frame.get(k) == Some(v));
        self.widened |= incoming.widened;
        self.unmodeled |= incoming.unmodeled;
        self.join_collections(&before, incoming);
        // UNTRACKED-BASE-NULL-JOIN-DISCHARGE hook (rule 83).
        null_join_route::join(self, &before, incoming);
        // Binding-status correlation for RELEASED sites across null-cleared joins.
        released_binding_route::join(self, incoming);
        // Card R130-CFL-ARENA-EXT (rule 111).
        super::owned_unless::join(&mut self.owned_unless, &incoming.owned_unless);
        *self != before
    }

    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: join the element ranges of
    /// each collection, each side under its own scalar facts (`before` is
    /// this side as it was before the pointer join forgot them). Two sides
    /// that do not collapse to one form make the collection `Unknown`, which
    /// is absorbing, so the work list still terminates. Index facts are
    /// intersected.
    pub(super) fn join_collections(&mut self, before: &Self, incoming: &Self) {
        use crate::indexed_collection::{Collection, Ranges};
        // A vacuous side reaches here with no execution: the other side's
        // collection facts stand.
        if incoming.collection_vacuous && !before.collection_vacuous {
            self.restore_collection_facts(before);
            return;
        }
        if before.collection_vacuous {
            self.restore_collection_facts(incoming);
            self.collection_vacuous = incoming.collection_vacuous;
            return;
        }
        self.clamped_zero = before
            .clamped_zero
            .intersection(&incoming.clamped_zero)
            .cloned()
            .collect();
        self.index_zero = before
            .index_zero
            .intersection(&incoming.index_zero)
            .cloned()
            .collect();
        self.counted_entry_zero = before
            .counted_entry_zero
            .intersection(&incoming.counted_entry_zero)
            .cloned()
            .collect();
        self.index_eq = before
            .index_eq
            .iter()
            .filter(|(k, v)| incoming.index_eq.get(*k) == Some(*v))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        self.index_bounds = intersect_bounds(&before.index_bounds, &incoming.index_bounds);
        if before.collections.is_empty() && incoming.collections.is_empty() {
            return;
        }
        let owners = before
            .collections
            .keys()
            .chain(incoming.collections.keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        for owner in owners {
            let mine = before.collections.get(&owner).cloned().unwrap_or_default();
            let theirs = incoming
                .collections
                .get(&owner)
                .cloned()
                .unwrap_or_default();
            let joined = match (&mine, &theirs) {
                (Collection::Known(left), Collection::Known(right)) => {
                    Ranges::join(left, before, right, incoming)
                        .map_or(Collection::Unknown, Collection::Known)
                }
                _ => Collection::Unknown,
            };
            self.collections.insert(owner, joined);
        }
    }

    pub(super) fn restore_collection_facts(&mut self, from: &Self) {
        self.collections = from.collections.clone();
        self.index_bounds = from.index_bounds.clone();
        self.clamped_zero = from.clamped_zero.clone();
        self.index_zero = from.index_zero.clone();
        self.counted_entry_zero = from.counted_entry_zero.clone();
        self.index_eq = from.index_eq.clone();
        self.collection_vacuous = from.collection_vacuous;
    }
}

pub(super) fn intersect_bounds(
    left: &BTreeMap<String, BTreeSet<crate::indexed_collection::Term>>,
    right: &BTreeMap<String, BTreeSet<crate::indexed_collection::Term>>,
) -> BTreeMap<String, BTreeSet<crate::indexed_collection::Term>> {
    left.iter()
        .filter_map(|(name, bounds)| {
            let common = bounds
                .intersection(right.get(name)?)
                .cloned()
                .collect::<BTreeSet<_>>();
            (!common.is_empty()).then(|| (name.clone(), common))
        })
        .collect()
}

/// C02-P-ALIAS: the may-alias facts in force on entry to one node.
///
/// They are computed by [`alias_facts`], a **separate** fixed point over the
/// same CFG, and never live in [`AbstractState`]. That separation is deliberate
/// and was forced by measurement: carrying them in the custody state changed
/// how often `AbstractState::join` reported a change, which reordered the
/// custody work list, and `report_leaks` runs on *intermediate* iterates of an
/// exit node rather than on its settled state. Two leak diagnostics appeared in
/// one corpus function from that reordering alone, with the rule's own refusal
/// disabled. Keeping the facts out of the custody state makes this card
/// scheduling-neutral; the underlying order-sensitivity of in-loop leak
/// reporting is recorded as follow-on `C02-P-ALIAS-LEAK-ORDER` and deliberately
/// not repaired here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct NodeAliasFacts {
    /// Names, and places with no name, released on some path reaching this
    /// node. A *may* fact, joined by union. Deliberately never cleared by a rebinding: reassigning the name
    /// that released an object does not resurrect the object.
    pub(super) released: BTreeSet<String>,
    /// Name pairs a pointer-inequality guard proved distinct on *every* path
    /// reaching this node, each stored with its two names in ascending order.
    /// A *must* fact, joined by intersection and dropped when either of its
    /// names is rebound.
    pub(super) distinct: BTreeSet<(String, String)>,
    /// Card **MAY-ALIAS-RELEASED-HERE**: plain names that currently MUST hold
    /// a freshly acquired heap identity created in this body (and not escaped),
    /// mapped to the plain names that MAY have been rebound after that
    /// acquisition on some path reaching this node.
    pub(super) fresh_tainted: BTreeMap<String, BTreeSet<String>>,
    /// Card **MAY-ALIAS-RELEASED-HERE**: for each `name ∈ released` whose EVERY
    /// release on EVERY path reaching this node was of a freshly acquired,
    /// unescaped body identity, the plain names that MAY have been rebound
    /// between that acquisition and the release. Absent for any `name` that
    /// had an unrestricted (non-fresh) release on some path.
    pub(super) released_fresh_tainted: BTreeMap<String, BTreeSet<String>>,
}

impl NodeAliasFacts {
    /// Join an incoming edge's facts. Returns whether anything changed.
    pub(super) fn absorb(&mut self, incoming: &Self) -> bool {
        let before = self.clone();
        crate::may_alias::join_release_provenance(
            &self.released,
            &mut self.fresh_tainted,
            &mut self.released_fresh_tainted,
            &incoming.released,
            &incoming.fresh_tainted,
            &incoming.released_fresh_tainted,
        );
        self.released.extend(incoming.released.iter().cloned());
        self.distinct
            .retain(|pair| incoming.distinct.contains(pair));
        *self != before
    }

    /// Whether a pointer-inequality guard proved these two names distinct here.
    pub(super) fn proved_distinct(&self, one: &str, other: &str) -> bool {
        let pair = if one <= other {
            (one.to_owned(), other.to_owned())
        } else {
            (other.to_owned(), one.to_owned())
        };
        self.distinct.contains(&pair)
    }

    /// Card **MAY-ALIAS-RELEASED-HERE**: whether every prior release of `peer`
    /// reaching this node was of a body-fresh identity acquired after `place`
    /// was last bound.
    pub(super) fn released_here_distinct(&self, place: &str, peer: &str) -> bool {
        crate::may_alias::released_here_discharges(&self.released_fresh_tainted, place, peer)
    }

    /// Card **MAY-ALIAS-RELEASED-HERE**: whether a release of `peer` occurring
    /// at this node itself releases a body-fresh identity acquired after
    /// `place` was last bound.
    pub(super) fn own_release_fresh_distinct(&self, place: &str, peer: &str) -> bool {
        crate::may_alias::released_here_discharges(&self.fresh_tainted, place, peer)
    }
}

/// The plain name one instruction *releases*, if any.
///
/// Exactly the sites at which [`apply_resource_action`] runs with `escape`
/// false: an explicit `Release`, and every declared `Released` position of a
/// contracted call. Consuming a value is deliberately outside v1
/// (`C02-P-ALIAS-CONSUME`).
pub(super) fn released_names(instruction: &LegacyInstruction) -> Vec<&str> {
    // Only a *plain name* is related by this rule: releasing `p->field`
    // releases a member, not the name `p`.
    let plain = |place: &str| crate::may_alias::place_root(place) == Some(place);
    match instruction {
        LegacyInstruction::Release { source } if plain(source) => vec![source.as_str()],
        LegacyInstruction::ContractCall {
            arguments,
            contract,
            ..
        } => contract
            .parameters
            .iter()
            .zip(arguments)
            .filter_map(|(mode, argument)| {
                matches!(
                    mode,
                    ResourceParameterMode::Released { .. }
                        | ResourceParameterMode::ReleasedIfHeap { .. }
                )
                .then_some(argument.as_deref()?)
                .filter(|place| plain(place))
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The names and the places one node releases (card MAY-ALIAS-RELEASED-PLACE).
pub(super) fn released_by(node: &LegacyCfgNode) -> impl Iterator<Item = &str> {
    released_names(&node.instruction)
        .into_iter()
        .chain(node.source_releases.iter().map(String::as_str))
}

/// The names one instruction binds, whose guard facts it therefore invalidates.
///
/// Exactly the destinations [`transfer`] and [`create_resource`] write.
pub(super) fn rebound_names(instruction: &LegacyInstruction) -> Vec<&str> {
    let mut names = match instruction {
        LegacyInstruction::Acquire { destination, .. }
        | LegacyInstruction::Alias { destination, .. }
        | LegacyInstruction::MoveOut { destination, .. }
        | LegacyInstruction::InteriorMoveOut { destination, .. }
        | LegacyInstruction::OpaqueValue { destination, .. }
        | LegacyInstruction::VaArgPointer { destination }
        | LegacyInstruction::ForgetScalar { destination }
        | LegacyInstruction::PointerStep { destination, .. }
        | LegacyInstruction::Clear { destination } => vec![destination.as_str()],
        LegacyInstruction::IndirectScalarAccess {
            destination: Some(destination),
            ..
        } => vec![destination.as_str()],
        LegacyInstruction::CountedLoopStep { index }
        | LegacyInstruction::DecrementLoopHeader { index, .. } => vec![index.as_str()],
        LegacyInstruction::ElementStore {
            index: crate::indexed_collection::IndexSpelling::PostIncrement(counter),
            ..
        } => vec![counter.as_str()],
        LegacyInstruction::ContractCall {
            destination,
            arguments,
            contract,
            ..
        } => {
            let mut names = destination.as_deref().into_iter().collect::<Vec<_>>();
            names.extend(contract.parameters.iter().zip(arguments).filter_map(
                |(mode, argument)| {
                    matches!(mode, ResourceParameterMode::Out { .. })
                        .then_some(argument.as_deref()?)
                },
            ));
            names
        }
        _ => Vec::new(),
    };
    // A guard is about two plain names, so only a plain destination can
    // invalidate one; `*out` and `p->field` name no such value.
    names.retain(|name| crate::may_alias::place_root(name) == Some(*name));
    names
}

/// Card **MAY-ALIAS-RELEASED-HERE**: the plain name that `instruction` freshly
/// acquires as a new heap object in this body, if any.
///
/// Only fresh heap allocations qualify: `Derived`, `Reallocated`, `Removed`,
/// `ArenaOrOwned`, and non-heap kinds (`Reference`, `DynamicLibrary`, etc.)
/// may alias an existing object and therefore stay fail-closed.
fn fresh_acquired_name(instruction: &LegacyInstruction) -> Option<&str> {
    let plain = |place: &str| crate::may_alias::place_root(place) == Some(place);
    match instruction {
        LegacyInstruction::Acquire { destination, .. } if plain(destination) => {
            Some(destination.as_str())
        }
        LegacyInstruction::ContractCall {
            destination: Some(destination),
            contract,
            container,
            retention,
            ..
        } if plain(destination)
            && container.is_none()
            && retention.is_none()
            && matches!(contract.result, ResourceReturnMode::Owned { .. })
            && matches!(contract.result_kind, ResourceKind::Heap)
            && taken_over(instruction).is_none() =>
        {
            Some(destination.as_str())
        }
        _ => None,
    }
}

/// Card SCALAR-POINTEE-COMBINED: the actuals a call with an owned result takes
/// over, when it takes any. Its result may be one of them, so it is no new
/// object: `m = k_adopt(u)` may leave `m` denoting what `u` did.
fn taken_over(instruction: &LegacyInstruction) -> Option<Vec<Option<&str>>> {
    let LegacyInstruction::ContractCall {
        arguments,
        contract,
        ..
    } = instruction
    else {
        return None;
    };
    if !matches!(contract.result, ResourceReturnMode::Owned { .. }) {
        return None;
    }
    let plain = |place: &&str| crate::may_alias::place_root(place) == Some(*place);
    let taken = crate::may_alias::taken_positions(contract)
        .into_iter()
        .map(|at| arguments.get(at).and_then(Option::as_deref).filter(plain))
        .collect::<Vec<_>>();
    (!taken.is_empty()).then_some(taken)
}

/// Card SCALAR-POINTEE-COMBINED: the sites of the owned results that may be an
/// object this body did not make, by the facts at each node. No provenance
/// discharge rests on one ([`is_new_site`]).
fn adopted_sites(cfg: &LegacyCfg, alias: &[NodeAliasFacts]) -> BTreeSet<usize> {
    cfg.nodes
        .iter()
        .zip(alias)
        .filter(|(node, facts)| {
            let call = match &node.instruction {
                LegacyInstruction::ElementStore {
                    call: Some(call), ..
                }
                | LegacyInstruction::SubObjectStore {
                    value: sub_object_store::StoredValue::Call(call),
                    ..
                } => call,
                other => other,
            };
            taken_over(call).is_some_and(|taken| {
                crate::may_alias::adopted_tainted(&facts.fresh_tainted, "", &taken).is_none()
            })
        })
        .flat_map(|(node, _)| instruction_produced_sites(&node.instruction))
        .collect()
}

/// Whether `site`, of whichever loop generation, is of an acquisition of this
/// body: `not_new` holds the caller's sites and the [`adopted_sites`].
pub(super) fn is_new_site(not_new: &BTreeSet<usize>, site: usize) -> bool {
    !not_new.contains(&site) && !not_new.contains(&crate::loop_generations::base(site))
}

/// C02-P-ALIAS: the may-alias facts on entry to every node of one CFG.
///
/// A separate forward fixed point, independent of custody: which releases have
/// run, which pointer inequalities a branch proved, and which releases were of
/// freshly acquired body identities depend only on the CFG's shape and its
/// instructions, never on the abstract state. Releases and taint sets only
/// grow while guards and fresh keys only shrink, all over finite sets, so it
/// terminates.
pub(super) fn alias_facts(cfg: &LegacyCfg) -> Vec<NodeAliasFacts> {
    let mut entry = vec![None::<NodeAliasFacts>; cfg.nodes.len()];
    entry[cfg.entry] = Some(NodeAliasFacts::default());
    let mut work = VecDeque::from([cfg.entry]);
    while let Some(node_id) = work.pop_front() {
        let Some(facts) = entry[node_id].clone() else {
            continue;
        };
        let node = &cfg.nodes[node_id];
        let mut out = facts;
        for name in released_by(node) {
            crate::may_alias::record_release_provenance(
                &mut out.released,
                &mut out.fresh_tainted,
                &mut out.released_fresh_tainted,
                name,
            );
        }
        // Card SCALAR-POINTEE-COMBINED: read before the call takes them.
        let adopted = match &node.instruction {
            LegacyInstruction::ContractCall {
                destination: Some(destination),
                contract,
                container: None,
                retention: None,
                ..
            } if crate::may_alias::place_root(destination) == Some(destination.as_str())
                && matches!(contract.result_kind, ResourceKind::Heap) =>
            {
                taken_over(&node.instruction)
                    .and_then(|taken| {
                        crate::may_alias::adopted_tainted(&out.fresh_tainted, destination, &taken)
                    })
                    .map(|tainted| (destination.clone(), tainted))
            }
            _ => None,
        };
        // Card MAY-ALIAS-RELEASED-HERE: invalidate freshness on any escape or
        // unmodeled instruction before processing rebindings/acquisitions.
        match &node.instruction {
            LegacyInstruction::Unknown { .. }
            | LegacyInstruction::OffsetReturn { .. }
            | LegacyInstruction::CallbackFormalCall { .. } => {
                out.fresh_tainted.clear();
            }
            LegacyInstruction::Escape { source } | LegacyInstruction::EscapeIfOwned { source } => {
                if let Some(root) = crate::may_alias::place_root(source) {
                    crate::may_alias::record_escape_for_fresh(&mut out.fresh_tainted, root);
                }
            }
            LegacyInstruction::Alias {
                destination,
                source,
            } if crate::may_alias::place_root(destination) != Some(destination.as_str()) => {
                if let Some(root) = crate::may_alias::place_root(source) {
                    crate::may_alias::record_escape_for_fresh(&mut out.fresh_tainted, root);
                }
            }
            LegacyInstruction::ContractCall {
                arguments,
                contract,
                container,
                retention,
                ..
            } => {
                for (mode, arg) in contract.parameters.iter().zip(arguments) {
                    let Some(arg) = arg.as_deref() else {
                        continue;
                    };
                    let escapes = container.is_some()
                        || retention.is_some()
                        || !matches!(
                            mode,
                            ResourceParameterMode::Borrowed
                                | ResourceParameterMode::Released { .. }
                                | ResourceParameterMode::ReleasedIfHeap { .. }
                        );
                    if escapes && let Some(root) = crate::may_alias::place_root(arg) {
                        crate::may_alias::record_escape_for_fresh(&mut out.fresh_tainted, root);
                    }
                }
            }
            _ => {}
        }
        let rebound = rebound_names(&node.instruction);
        if let LegacyInstruction::Alias {
            destination,
            source,
        } = &node.instruction
            && crate::may_alias::place_root(destination) == Some(destination.as_str())
            && crate::may_alias::place_root(source) == Some(source.as_str())
        {
            crate::may_alias::propagate_distinct_copy(&mut out.distinct, destination, source);
        } else {
            for &name in &rebound {
                out.distinct
                    .retain(|(left, right)| left != name && right != name);
            }
        }
        let fresh_dest = fresh_acquired_name(&node.instruction);
        if let Some(dest) = fresh_dest {
            crate::may_alias::record_fresh_acquisition(&mut out.fresh_tainted, dest);
        }
        for &name in &rebound {
            if Some(name) != fresh_dest {
                crate::may_alias::record_rebind_for_fresh(&mut out.fresh_tainted, name);
            }
        }
        out.fresh_tainted.extend(adopted);
        for (edge, &successor) in node.successors.iter().enumerate() {
            let mut edge_out = out.clone();
            if let LegacyInstruction::BranchOnDistinct {
                left,
                right,
                true_is_distinct,
            } = &node.instruction
            {
                let distinct = if edge == 0 {
                    *true_is_distinct
                } else {
                    !*true_is_distinct
                };
                if distinct {
                    let pair = if left <= right {
                        (left.clone(), right.clone())
                    } else {
                        (right.clone(), left.clone())
                    };
                    edge_out.distinct.insert(pair);
                }
            }
            let changed = match &mut entry[successor] {
                Some(current) => current.absorb(&edge_out),
                slot @ None => {
                    *slot = Some(edge_out);
                    true
                }
            };
            if changed {
                work.push_back(successor);
            }
        }
    }
    entry.into_iter().map(Option::unwrap_or_default).collect()
}

/// C02-P-ALIAS: the provenance discharge.
///
/// `place` is bound here to exactly one live identity **this body acquired**.
/// A body-made acquisition returns an object distinct from every object live
/// when it ran, so the projection's own identity for `place` answers the
/// question and no peer's release can reach it. A caller-held entry site is
/// deliberately *not* provenance: two formals carrying declared entry custody
/// are exactly the pair this card exists for.
pub(super) fn distinct_by_provenance(
    state: &AbstractState,
    not_new: &BTreeSet<usize>,
    place: &str,
) -> bool {
    let Some(pointer) = state.pointers.get(place) else {
        return false;
    };
    if pointer.unknown || pointer.may_be_null || pointer.targets.len() != 1 {
        return false;
    }
    pointer.targets.iter().all(|site| {
        is_new_site(not_new, *site)
            && state.resources.get(site) == Some(&LIVE)
            && !state.unresolved_effect_sites.contains(site)
    })
}

/// Card **MAY-ALIAS-VOID-RELEASE**: whether a released plain function-local
/// `void *` has fresh local provenance here — either definitely null, or bound
/// exclusively to live body-acquired identities with no unresolved effects and
/// no other variable, link, container, retention, or publication sharing them.
pub(super) fn has_fresh_local_void_provenance(
    state: &AbstractState,
    not_new: &BTreeSet<usize>,
    name: &str,
) -> bool {
    let Some(pointer) = state.pointers.get(name) else {
        return false;
    };
    if pointer.unknown {
        return false;
    }
    if pointer.targets.is_empty() {
        return pointer.may_be_null;
    }
    pointer.targets.iter().all(|site| {
        is_new_site(not_new, *site)
            && state.resources.get(site) == Some(&LIVE)
            && !state.unresolved_effect_sites.contains(site)
            && !state.published_may.contains(site)
            && !state
                .pointers
                .iter()
                .any(|(other, ptr)| other != name && ptr.targets.contains(site))
            && !state
                .contained
                .values()
                .any(|children| children.contains(site))
            && !state
                .field_links
                .values()
                .any(|fields| fields.values().any(|children| children.contains(site)))
            && !state
                .partial_links
                .values()
                .any(|fields| fields.values().any(|children| children.contains(site)))
            && !state
                .conditional_links
                .values()
                .any(|fields| fields.values().any(|children| children.contains(site)))
            && !state
                .retained
                .iter()
                .any(|(held, _)| *held == crate::retained_by::HeldObject::Site(*site))
    })
}

/// ALIAS-LOCALS: whether the projection's own bindings show these two names
/// denote one object here. See [`crate::may_alias::definitely_aliased`].
///
/// Read-only against the custody state, exactly like [`distinct_by_provenance`],
/// so it cannot perturb the custody work list.
pub(super) fn definitely_aliased(state: &AbstractState, one: &str, other: &str) -> bool {
    let (Some(left), Some(right)) = (state.pointers.get(one), state.pointers.get(other)) else {
        return false;
    };
    fn denote(pointer: &AbstractPointer) -> crate::may_alias::Denotation<'_> {
        crate::may_alias::Denotation {
            targets: &pointer.targets,
            unknown: pointer.unknown,
            may_be_null: pointer.may_be_null,
        }
    }
    crate::may_alias::definitely_aliased(denote(left), denote(right))
}

/// ALIAS-LOCALS: the pointer-inequality discharge, with the definite-alias
/// exception.
///
/// A `BranchOnDistinct` edge discharges the pair only while the projection has
/// not itself decided that the two names denote one object. When it has, the
/// branch and the identity model contradict each other; refusing is strictly
/// the more refusing of the two answers, and it is the only one that does not
/// let a source-level comparison overrule the projection's own bindings.
pub(super) fn distinct_by_guard(
    state: &AbstractState,
    alias: &NodeAliasFacts,
    place: &str,
    peer: &str,
) -> bool {
    alias.proved_distinct(place, peer) && !definitely_aliased(state, place, peer)
}

/// Card **MAY-ALIAS-RELEASED-HERE**: the released-here provenance discharge,
/// with the definite-alias exception.
///
/// Discharges a read of `place` against a prior release of `peer` when every
/// release of `peer` reaching this node was of a body-fresh, unescaped heap
/// identity acquired after `place` was last bound, and the custody state has
/// not bound `place` and `peer` to one identity.
pub(super) fn distinct_by_released_here(
    state: &AbstractState,
    alias: &NodeAliasFacts,
    place: &str,
    peer: &str,
) -> bool {
    alias.released_here_distinct(place, peer) && !definitely_aliased(state, place, peer)
}

/// Card **MAY-ALIAS-RELEASED-HERE**: same discharge for a release of `peer`
/// occurring on the current node itself (same-line `k_free(p); return q->n;`).
pub(super) fn distinct_by_own_release_here(
    state: &AbstractState,
    alias: &NodeAliasFacts,
    place: &str,
    peer: &str,
) -> bool {
    alias.own_release_fresh_distinct(place, peer) && !definitely_aliased(state, place, peer)
}

/// C02-P-ALIAS: refuse each modeled read whose base may denote an object some
/// peer's release already destroyed.
///
/// Reported as the existing `UnknownAlias` — no diagnostic code is added,
/// changed or downgraded — naming the read place and the peer that compromises
/// it, in the `owner/source` composite spelling this module already uses. The
/// diagnostic poisons the path, so the exit it reaches supports no custody
/// claim, and the call's own effects still apply exactly as before: this rule
/// can turn `Safe` into `Unknown` and can never hide a leak.
pub(super) fn require_unaliased_reads(
    function: &str,
    line: usize,
    reads: &[AliasPeers],
    state: &AbstractState,
    not_new: &BTreeSet<usize>,
    alias: &NodeAliasFacts,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for read in reads {
        if distinct_by_provenance(state, not_new, &read.place) {
            continue;
        }
        for peer in &read.peers {
            if alias.released.contains(peer)
                && !distinct_by_guard(state, alias, &read.place, peer)
                && !distinct_by_released_here(state, alias, &read.place, peer)
            {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: format!("{}/{peer}", read.place),
                    },
                });
            }
        }
    }
}

impl AbstractState {
    /// Join the B08 field-link relation.
    ///
    /// The union alone would be unsound in the escaping direction: a child
    /// linked on one path only would be carried away by an escape of the
    /// aggregate on a path that never stored it, hiding a leak. Card
    /// **B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED** (rule 11c): every child in
    /// the symmetric difference is recorded as a *partial* link, which the
    /// escape refuses and a member read declines. It used to be recorded as
    /// an unresolved effect that no diagnostic reported, so the exit stayed
    /// `Safe` with the child's leak withheld. The union and the partial
    /// triples both only grow, so the work list still terminates.
    pub(super) fn join_field_links(
        &mut self,
        before_resources: &BTreeMap<usize, u8>,
        incoming: &Self,
    ) {
        field_link_join_route::join_with_resources(self, before_resources, incoming);
    }
}

/// Card **CG10-UNTRACKED-ALIAS-RETURN**: whether a function contract's result
/// mode claims an owned-return custody obligation.
pub(crate) fn has_owned_return_contract(contract: &ResourceFunctionContract) -> bool {
    matches!(
        contract.result,
        ResourceReturnMode::Owned { .. }
            | ResourceReturnMode::Removed { .. }
            | ResourceReturnMode::Reallocated { .. }
            | ResourceReturnMode::ArenaOrOwned { .. }
    )
}

/// Custody the caller hands to a function's formal parameters, derived from the
/// contract in force for that function.
///
/// Parameter resources are *caller-owned*: they are seeded live at entry and
/// exempt from exit-leak reporting, because discharging them is the caller's
/// obligation, not the callee's. Their exit disposition is what the summary
/// claims about the call, and [`crate::legacy_summary`] checks that claim.
#[derive(Clone, Debug, Default)]
pub(crate) struct EntryCustody {
    /// Rule 36a. Internal checked-frame activation, never contract data.
    pub(crate) allow_self_init_frame: bool,
    pub(super) state: AbstractState,
    /// Abstract site bound to each formal parameter, when the contract gives
    /// that parameter observable custody. `None` for `Borrowed`/`Out` modes.
    pub(crate) parameter_sites: Vec<Option<usize>>,
    /// Place a formal declared `Out` writes through, as `*name`. Nothing is
    /// bound at entry — the callee *initializes* the slot — but naming it is
    /// what makes `*name = …` a modeled store instead of an unmodeled one.
    pub(crate) out_slots: Vec<Option<String>>,
    /// Whether the contract's result may be null. A body may return a
    /// possibly-null place only when its own contract says the caller has to
    /// null-check the result; otherwise the escape reports an unresolved alias.
    pub(crate) result_nullable: bool,
    /// Card **CG10-UNTRACKED-ALIAS-RETURN**: whether the contract in force
    /// claims an owned-return custody result (`Owned`, `Removed`,
    /// `Reallocated`, or `ArenaOrOwned`). Returning an untracked alias under
    /// rule 77a's conditions is refused whenever this is set.
    pub(crate) owned_return_contract: bool,
    /// Card **W43-RESULT-ALIAS-RETURNED**: the *name-only* sites of the
    /// borrowed formals a derived result may be derived from, keyed by site to
    /// the formal's position.
    ///
    /// Each such formal is bound to one site so that a pointer derived from it
    /// carries that site as its target, but the site is **not a resource**: it
    /// has no status, so every custody-bearing use of the formal (a release, a
    /// consumption, an escape, an `Owned` position, an aggregate owner, a
    /// bound read) fails the live-identity check it already has and refuses.
    /// The formal therefore stays exactly as borrowed as the summary claims,
    /// and nothing is exempted from leak reporting because nothing is owned.
    /// Empty for every contract whose result is not `Derived`.
    pub(crate) derived_bases: BTreeMap<usize, usize>,
    /// Card **W43-DESCRIPTOR-RESOURCE-TRACKING**: the non-heap kind of each
    /// formal site, from the contract the body is checked against. A probe
    /// contract names none, so every probed formal is heap, and a body that
    /// releases one with another kind's release refuses its own summary.
    pub(crate) site_kinds: BTreeMap<usize, ResourceKind>,
    /// Card **DETACH-RESULT-WRAPPER-COMPOSITION** (rule 33): the selection a
    /// checked selection frame's own row is analysed under. `None` for every
    /// other entry.
    pub(crate) selection: Option<selection_route::SelectionEntry>,
    /// Card **LIST-ENTRY-RELEASE-IDENTITY** (gateway rule 43): the formals'
    /// names by position, as [`Self::build`] received them; empty for an
    /// entry built any other way, which no `ElementsReleased` clause matches.
    pub(crate) parameter_names: Vec<Option<String>>,
    /// Card **R134-5** (gateway rule 117): `(synthetic_local, formal_name)`
    /// pairs for in-out reallocated buffer slots whose single live non-null
    /// identity at exit is discharged back to the caller.
    pub(crate) inout_realloc_slots: Vec<(String, String)>,
    /// Card **R134-5** (gateway rule 117): entry acquisition line for each
    /// synthetic in-out reallocated slot's initial identity `s0`.
    pub(crate) inout_slot_entry_lines: BTreeMap<usize, usize>,
}

impl EntryCustody {
    /// Build the entry state a contract prescribes, or `None` when the
    /// parameter list and the contract cannot be lined up exactly.
    pub(crate) fn build(
        cfg: &LegacyCfg,
        parameters: &[Option<String>],
        contract: &ResourceFunctionContract,
    ) -> Option<Self> {
        if contract.parameters.len() != parameters.len() {
            return None;
        }
        // Card U11 / Z1 (§C04.24.2 / §C04.32): a struct-field
        // arena-conditional return cannot be seeded with a single entry
        // custody without splitting on the runtime nullness of `base->field`;
        // fail closed.
        if contract.struct_field_arena_return.is_some() {
            return None;
        }
        // Card U13 / AA1 (§C04.15.2 / §C04.33): a multi-parent borrowed return
        // cannot be seeded with a single-parent entry custody; fail closed.
        if contract.multi_parent_borrow.is_some() {
            return None;
        }
        let base = first_free_site(cfg);
        let mut custody = Self {
            allow_self_init_frame: false,
            state: AbstractState::default(),
            parameter_sites: vec![None; parameters.len()],
            out_slots: vec![None; parameters.len()],
            result_nullable: match contract.result {
                ResourceReturnMode::None => false,
                ResourceReturnMode::Owned { nullable }
                | ResourceReturnMode::Reallocated { nullable, .. }
                | ResourceReturnMode::Removed { nullable, .. } => nullable,
                // Card W43-RESULT-ALIAS-RETURNED (amending W43-LIBC-RESULT-ALIAS,
                // which answered `None` here): a derived result escapes
                // nothing, so no escape consults this flag.
                ResourceReturnMode::Derived { .. } => false,
                // Card U3 (§C04.24): an arena-conditional return cannot be
                // seeded with a single entry custody without splitting on the
                // runtime nullness of `arena_param`; fail closed.
                ResourceReturnMode::ArenaOrOwned { .. } => return None,
            },
            owned_return_contract: has_owned_return_contract(contract),
            derived_bases: BTreeMap::new(),
            site_kinds: BTreeMap::new(),
            selection: None,
            parameter_names: parameters.to_vec(),
            inout_realloc_slots: Vec::new(),
            inout_slot_entry_lines: BTreeMap::new(),
        };
        if let ResourceReturnMode::Derived { parameter, .. } = contract.result {
            // The base must be a borrowed, named formal: the summary claims the
            // body performs no custody effect on it.
            if contract.parameters.get(parameter) != Some(&ResourceParameterMode::Borrowed) {
                return None;
            }
            let name = parameters.get(parameter)?.as_ref()?;
            custody.seed_derived_base(parameter, name, base.checked_add(parameter)?);
        }
        for (index, mode) in contract.parameters.iter().copied().enumerate() {
            let nullable = match mode {
                // Nothing is bound: the body may not treat the formal as a
                // resource it already owns.
                ResourceParameterMode::Borrowed => continue,
                // An `Out` formal is *written* by the callee. Nothing is bound
                // at entry either, but the slot it writes through is named so
                // the store can be modeled and observed at every exit.
                ResourceParameterMode::Out { .. } => {
                    let name = parameters[index].as_ref()?;
                    custody.out_slots[index] = Some(format!("*{name}"));
                    continue;
                }
                ResourceParameterMode::Owned { nullable }
                | ResourceParameterMode::Consumed { nullable }
                | ResourceParameterMode::Released { nullable }
                | ResourceParameterMode::Stored { nullable, .. }
                | ResourceParameterMode::Removed { nullable, .. } => nullable,
                // Card U2 (§C04.25): an origin-dispatched destructor cannot be
                // seeded with a single entry custody without splitting on the
                // runtime origin flag; fail closed.
                ResourceParameterMode::ReleasedIfHeap { .. } => return None,
            };
            let name = parameters[index].as_ref()?;
            let site = base.checked_add(index)?;
            let kind = contract.parameter_kind(index);
            if !kind.is_heap() {
                custody.site_kinds.insert(site, kind);
            }
            custody.state.resources.insert(site, LIVE);
            custody.state.pointers.insert(
                name.clone(),
                AbstractPointer {
                    targets: BTreeSet::from([site]),
                    unknown: false,
                    may_be_null: nullable,
                    derivation: Derivation::Identity,
                },
            );
            if nullable {
                custody.state.nullable_sites.insert(site);
            }
            custody.parameter_sites[index] = Some(site);
        }
        // Card FB-RETRY-OR6-ELEMENT-IDENTITY (gateway rule 91).
        container_publication::carried_link::seed(
            &mut custody.state,
            &custody.parameter_sites,
            contract,
        );
        // A Removed formal is supplied inside its owner's aggregate, not in
        // direct custody. Bind every formal first so argument order cannot
        // change the owner identity. Unsupported owner shapes fail closed.
        for (index, mode) in contract.parameters.iter().copied().enumerate() {
            if let ResourceParameterMode::Removed {
                owner_parameter, ..
            } = mode
            {
                if index == owner_parameter
                    || !matches!(
                        contract.parameters.get(owner_parameter),
                        Some(ResourceParameterMode::Owned { nullable: false })
                    )
                {
                    return None;
                }
                let child = custody.parameter_sites[index]?;
                let owner = custody
                    .parameter_sites
                    .get(owner_parameter)
                    .copied()
                    .flatten()?;
                custody.state.resources.insert(child, CONTAINED);
                custody
                    .state
                    .contained
                    .entry(owner)
                    .or_default()
                    .insert(child);
            }
        }
        Some(custody)
    }

    /// Card **W43-RESULT-ALIAS-RETURNED**: bind the borrowed formal at
    /// `index` to the name-only `site` (see [`Self::derived_bases`]).
    ///
    /// The binding may be null — a borrowed formal can be — so a null test on
    /// it keeps both edges, and no path is deleted by the seeding. The site is
    /// deliberately left out of `state.resources`.
    pub(crate) fn seed_derived_base(&mut self, index: usize, name: &str, site: usize) {
        self.state.pointers.insert(
            name.to_owned(),
            AbstractPointer {
                targets: BTreeSet::from([site]),
                unknown: false,
                may_be_null: true,
                derivation: Derivation::Identity,
            },
        );
        self.derived_bases.insert(site, index);
    }

    /// Card **W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL**: seed a borrowed formal
    /// as definitely `NULL` (`targets = {}`, `unknown = false`,
    /// `may_be_null = true`) to verify that every exit path with that formal
    /// equal to `NULL` returns `NULL` without acquiring or escaping any
    /// resource.
    pub(crate) fn seed_definitely_null_formal(&mut self, name: &str) {
        self.state.pointers.insert(
            name.to_owned(),
            AbstractPointer {
                targets: BTreeSet::new(),
                unknown: false,
                may_be_null: true,
                derivation: Derivation::Identity,
            },
        );
    }

    /// Sites the caller — not this body — is responsible for discharging at a
    /// given exit: every formal the contract bound, plus whatever each out
    /// slot holds there, because an `Out` contract hands that resource back.
    ///
    /// The out part is read from the exit state rather than fixed up front, so
    /// a resource overwritten in the slot (`*out = p; *out = q;`) loses its
    /// exemption and is reported as the leak it is.
    pub(super) fn exempt_sites(&self, state: &AbstractState) -> BTreeSet<usize> {
        let mut sites = self
            .parameter_sites
            .iter()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>();
        for place in self.out_slots.iter().flatten() {
            if let Some(pointer) = state.pointers.get(place)
                && widened_out_slot::exemptible_out_pointer(state, pointer)
            {
                sites.extend(pointer.targets.iter().copied());
            }
        }
        // Card R134-5 (rule 117): an in-out reallocated slot discharges its
        // live non-null identity on `Discharge`, leaks on `NoDischarge`, and
        // stays `Unknown` (`inout-realloc-slot-undecided`) on `Refuse`.
        for (slot_var, _) in &self.inout_realloc_slots {
            sites.extend(super::inout_realloc_slot::exempt_sites(
                state,
                slot_var,
                &self.inout_slot_entry_lines,
            ));
        }
        sites
    }

    /// Places a store may legitimately target in this analysis.
    pub(super) fn sanctioned_places(&self) -> BTreeSet<&str> {
        self.out_slots
            .iter()
            .flatten()
            .map(String::as_str)
            .collect()
    }
}

/// The first abstract site that no acquisition in `cfg` already uses.
pub(crate) fn first_free_site(cfg: &LegacyCfg) -> usize {
    cfg.nodes
        .iter()
        .flat_map(|node| instruction_produced_sites(&node.instruction))
        .max()
        .map_or(0, |site| site.saturating_add(1))
}

/// What one reachable exit of a function does to the custody it was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExitObservation {
    /// Disposition of each bound formal parameter site at this exit.
    pub(crate) parameters: Vec<Option<SiteDisposition>>,
    pub(crate) returned: ReturnedValue,
    /// What each declared out slot holds at this exit.
    pub(crate) out_slots: Vec<Option<OutSlotValue>>,
    /// Containment whose *owner* is a site the caller holds — a formal, or a
    /// resource handed back through an out slot. A summary may only claim such
    /// an attachment through an explicit `Stored` mode; anything else here is
    /// a transfer invisible at the call site, and refutes the summary.
    pub(crate) caller_containment: BTreeMap<usize, BTreeSet<usize>>,
    /// Reallocation replacements that this exit left unresolved.
    pub(crate) pending_replacements: BTreeMap<usize, BTreeSet<usize>>,
    /// Card **W43-RESULT-ALIAS-RETURNED**: whether some custody effect reached
    /// a name-only derived base ([`EntryCustody::derived_bases`]) on the way to
    /// this exit — the site acquired a status (a nullable release, an escape, a
    /// cascade through an aggregate that held it) or an unresolved effect. A
    /// derived-result summary claims its base is borrowed, so it requires this
    /// to be `false` at every exit. Always `false` when there is no such base.
    pub(crate) derived_base_touched: bool,
    /// Card **DETACH-RESULT-WRAPPER-COMPOSITION** (rule 33): the selected
    /// child's disposition at this exit, under a selection entry only.
    pub(crate) selected: Option<SiteDisposition>,
    /// Card **W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL**: whether this exit
    /// returns definitely `NULL` (an explicit null pointer constant on a
    /// derived-return CFG, or a pointer variable proved definitely `NULL`).
    pub(crate) returned_definitely_null: bool,
    /// Card **W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL**: whether any locally
    /// produced resource site (not an entry parameter site) is present in
    /// `state.resources` at this exit.
    pub(crate) acquired_local_site: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteDisposition {
    Live,
    Released,
    Escaped,
    Contained,
    /// The site left the state on this path (a refuted nullable acquisition).
    Absent,
    /// Several dispositions joined; no single custody claim describes it.
    Mixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReturnedValue {
    /// The exit returns no modeled resource place (including a null constant).
    None,
    Site {
        site: usize,
        nullable: bool,
        disposition: SiteDisposition,
        /// Card W43-DESCRIPTOR-RESOURCE-TRACKING: the returned identity's kind.
        kind: ResourceKind,
    },
    /// The returned place denotes more than one site, or an unknown one.
    Ambiguous,
    /// Card **W43-RESULT-ALIAS-RETURNED**: a null pointer constant, observed
    /// only on a CFG built for derived-result validation (elsewhere such an
    /// exit is a `NoOp` and reads [`Self::None`]). Every consumer but the
    /// derived-result check treats it exactly as `None`.
    Null,
    /// Card **W43-RESULT-ALIAS-RETURNED**: a derived binding over exactly one
    /// site. Before this card it read [`Self::Ambiguous`], and every consumer
    /// but the derived-result check still treats it so.
    Derived {
        site: usize,
        extent: DerivedExtent,
        /// The binding's relative nullness (see [`Derivation::Derived`]).
        nullable: bool,
        const_dropped: bool,
    },
}

/// One site delivered through an out slot in a mutually exclusive join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeliveredSite {
    pub(crate) site: usize,
    pub(crate) nullable: bool,
    pub(crate) disposition: SiteDisposition,
    pub(crate) kind: ResourceKind,
}

/// What an out slot holds at one exit. `Unwritten` is deliberately distinct
/// from `Null`: a slot the callee never stored to leaves the caller's variable
/// as it was, which no `Out` mode describes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OutSlotValue {
    /// The slot was never stored to on this path.
    Unwritten,
    /// The slot definitely holds a null pointer.
    Null,
    Site {
        site: usize,
        nullable: bool,
        disposition: SiteDisposition,
        /// Card W43-DESCRIPTOR-RESOURCE-TRACKING: the delivered identity's kind.
        kind: ResourceKind,
    },
    /// Card CUSTODY-BREAKAGE-OUT-PARAMETER-SINK: the slot holds a join of
    /// pairwise mutually exclusive sites (at most one live on any path),
    /// each observed individually.
    MutuallyExclusiveSites(Vec<DeliveredSite>),
    /// The slot denotes more than one site, or an unknown one.
    Ambiguous,
}

pub(super) fn observe_out_slot(
    state: &AbstractState,
    place: &str,
    kinds: &BTreeMap<usize, ResourceKind>,
) -> OutSlotValue {
    match state.pointers.get(place) {
        None => OutSlotValue::Unwritten,
        // Card W43-LIBC-RESULT-ALIAS: a derived pointer is not the identity it
        // targets, so a slot holding one delivers no custody a summary could
        // name.
        Some(pointer) if pointer.unknown || !pointer.derivation.is_identity() => {
            OutSlotValue::Ambiguous
        }
        Some(pointer) if pointer.targets.len() > 1 => {
            widened_out_slot::observe_multi_site(state, pointer, kinds)
        }
        // Card W43-INDEXED-RESOURCE-COLLECTIONS: an array still owing elements
        // delivers more than the identity a summary can name.
        Some(pointer)
            if pointer
                .targets
                .first()
                .is_some_and(|site| carries_collection(state, *site)) =>
        {
            OutSlotValue::Ambiguous
        }
        Some(pointer) => match pointer.targets.first().copied() {
            None => OutSlotValue::Null,
            Some(site) => OutSlotValue::Site {
                site,
                nullable: pointer.may_be_null || state.nullable_sites.contains(&site),
                disposition: site_disposition(state, site),
                kind: kind_of(kinds, site),
            },
        },
    }
}

pub(super) fn site_disposition(state: &AbstractState, site: usize) -> SiteDisposition {
    if state.unresolved_effect_sites.contains(&site) {
        return SiteDisposition::Mixed;
    }
    match state.resources.get(&site).copied() {
        None => SiteDisposition::Absent,
        Some(LIVE) => SiteDisposition::Live,
        Some(RELEASED) => SiteDisposition::Released,
        Some(ESCAPED) => SiteDisposition::Escaped,
        Some(CONTAINED) => SiteDisposition::Contained,
        Some(_) => SiteDisposition::Mixed,
    }
}

/// Containment a caller could observe: the declared `Stored` relation, plus
/// every B08 field link. A field link whose owner the caller holds is a
/// transfer invisible at the call site, so it must reach
/// [`crate::legacy_summary`]'s observation check and refute any summary that
/// does not declare it. The store admission already refuses a caller-held
/// aggregate, so this is defence in depth rather than a reachable case.
pub(super) fn caller_visible_containment(
    state: &AbstractState,
) -> BTreeMap<usize, BTreeSet<usize>> {
    let mut containment = state.contained.clone();
    for (owner, fields) in &state.field_links {
        let children = containment.entry(*owner).or_default();
        for linked in fields.values() {
            children.extend(linked.iter().copied());
        }
    }
    containment
}

pub(super) fn observe_exit(
    node: &LegacyCfgNode,
    state: &AbstractState,
    entry: &EntryCustody,
    // Card W43-INDEX-TRAVERSAL & W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE:
    // the traversal names, whose non-descriptor declared scalars return no
    // custody when their binding is target-free (see the `EscapeIfOwned`
    // transfer arm).
    traversal: &TraversalNames,
    kinds: &BTreeMap<usize, ResourceKind>,
) -> ExitObservation {
    let returned = match &node.instruction {
        LegacyInstruction::ExactFormalReturn { source, parameter } => {
            match exact_formal_return::classify(state, source, *parameter, &entry.derived_bases) {
                exact_formal_return::Flow::Null => ReturnedValue::Null,
                exact_formal_return::Flow::Exact(site) => ReturnedValue::Derived {
                    site,
                    extent: DerivedExtent::Exact,
                    nullable: false,
                    const_dropped: false,
                },
                exact_formal_return::Flow::Refuse => ReturnedValue::Ambiguous,
            }
        }
        LegacyInstruction::DerivedMemberReturn { base, kind } => {
            let derived_bases: BTreeSet<usize> = entry.derived_bases.keys().copied().collect();
            let null_joined = transfer::null_join_route::refuses_premise(state, base);
            match super::derived_member_return::classify(
                state,
                base,
                *kind,
                &derived_bases,
                null_joined,
            ) {
                super::derived_member_return::Flow::Derived(site) => ReturnedValue::Derived {
                    site,
                    extent: DerivedExtent::Borrowed,
                    nullable: true,
                    const_dropped: false,
                },
                super::derived_member_return::Flow::Refuse => ReturnedValue::Ambiguous,
            }
        }

        LegacyInstruction::EscapeIfOwned { source } if source == return_call::NULL_RETURN_PLACE => {
            ReturnedValue::Null
        }
        LegacyInstruction::EscapeIfOwned { source } | LegacyInstruction::Escape { source } => {
            match state.pointers.get(source) {
                None => ReturnedValue::None,
                Some(pointer)
                    if traversal.is_custody_free_scalar(source) && pointer.targets.is_empty() =>
                {
                    ReturnedValue::None
                }
                // Card W43-RESULT-ALIAS-RETURNED: a derived binding over one
                // resolved site is reported as such; only the derived-result
                // check reads it, and everything else treats it as ambiguous.
                Some(pointer) if published_derived_exit(pointer).is_some() => {
                    published_derived_exit(pointer).expect("guarded by the arm")
                }
                // Card W43-LIBC-RESULT-ALIAS: nor does a returned derived
                // pointer (whose escape the transfer already refused).
                Some(pointer)
                    if pointer.unknown
                        || pointer.targets.len() > 1
                        || !pointer.derivation.is_identity() =>
                {
                    ReturnedValue::Ambiguous
                }
                Some(pointer) => match pointer.targets.first().copied() {
                    // A definitely-null place returns no resource.
                    None => ReturnedValue::None,
                    Some(site) => ReturnedValue::Site {
                        site,
                        nullable: pointer.may_be_null || state.nullable_sites.contains(&site),
                        disposition: site_disposition(state, site),
                        kind: kind_of(kinds, site),
                    },
                },
            }
        }
        _ => ReturnedValue::None,
    };
    // Card W43-INDEXED-RESOURCE-COLLECTIONS: a returned array still owing
    // elements is more than the identity a summary can name.
    let returned = match returned {
        ReturnedValue::Site { site, .. } if carries_collection(state, site) => {
            ReturnedValue::Ambiguous
        }
        other => other,
    };
    // Card R130-CFL-ARENA-EXT (rule 111 (4)): no summary hands on a result
    // an arena may keep.
    let returned = super::owned_unless::observe_returned(state, returned);
    let returned_definitely_null = match &node.instruction {
        LegacyInstruction::EscapeIfOwned { source } if source == return_call::NULL_RETURN_PLACE => {
            true
        }
        LegacyInstruction::ExactFormalReturn { source, parameter } => matches!(
            exact_formal_return::classify(state, source, *parameter, &entry.derived_bases),
            exact_formal_return::Flow::Null
        ),
        LegacyInstruction::EscapeIfOwned { source } | LegacyInstruction::Escape { source } => {
            !traversal.is_custody_free_scalar(source)
                && state.pointers.get(source).is_some_and(|pointer| {
                    !pointer.unknown
                        && pointer.targets.is_empty()
                        && pointer.may_be_null
                        && pointer.derivation.is_identity()
                })
        }
        _ => false,
    };
    let acquired_local_site = state
        .resources
        .keys()
        .any(|site| !entry.parameter_sites.contains(&Some(*site)));
    let exempt = entry.exempt_sites(state);
    ExitObservation {
        parameters: entry
            .parameter_sites
            .iter()
            .map(|site| {
                site.map(|site| {
                    // Card FB-RETRY-OR6-ELEMENT-IDENTITY (gateway rule 91).
                    container_publication::carried_link::observe(
                        &entry.state,
                        state,
                        site,
                        site_disposition(state, site),
                    )
                })
            })
            .collect(),
        returned,
        out_slots: entry
            .out_slots
            .iter()
            .map(|place| {
                place.as_deref().map(|place| {
                    super::owned_unless::observe_out_slot(
                        state,
                        observe_out_slot(state, place, kinds),
                    )
                })
            })
            .collect(),
        caller_containment: caller_visible_containment(state)
            .iter()
            .filter(|(owner, children)| exempt.contains(owner) && !children.is_empty())
            .map(|(owner, children)| (*owner, children.clone()))
            .collect(),
        pending_replacements: state.conditional_replacements.clone(),
        derived_base_touched: entry.derived_bases.keys().any(|site| {
            state.resources.contains_key(site) || state.unresolved_effect_sites.contains(site)
        }),
        selected: entry
            .selection
            .as_ref()
            .map(|selection| site_disposition(state, selection.phantom)),
        returned_definitely_null,
        acquired_local_site,
    }
}

/// `ALIAS-LOCALS-BORROW-LIVENESS`: refuse every `Borrowed` actual the
/// projection's own bindings show is a **definitely released** identity.
///
/// Card ALIAS-LOCALS recorded that a `Borrowed` position had no implemented
/// precondition at all, so a body could hand a callee an identity this
/// projection records `RELEASED` and be certified `Safe`. The decision is
/// [`crate::borrow_liveness::borrowed_actual_liveness`]; this function only
/// locates the positions and publishes the refusal.
///
/// Three deliberate bounds, each recorded in
/// `docs/reports/remaining-borrow-liveness/README.md`:
///
/// * **Settled states only.** The pass runs after the work list is stable and
///   reads `incoming[node]` — the state *entering* the call, before any of this
///   call's own parameter effects. A precondition is evaluated in the
///   pre-state, so `f(p /*released*/, p /*borrowed*/)` is not refused here; the
///   release side already has its own diagnostics.
/// * **Plain names only.** A `BASE->FIELD` bound read and a member-address
///   actual are governed by O04-READ-BOUND / O04-B09B10, whose admissions
///   already require the identity to be `LIVE` (`bound_read_resolves`,
///   `resolved_aggregate_owner`). Restating it here would double-report against
///   another card's channel without adding a refusal.
/// * **Read-only.** Nothing is written to any `AbstractState`, so the custody
///   fixed point, the leak inventory and every per-exit residual are unchanged
///   by construction (`C02-P-ALIAS-LEAK-ORDER` undisturbed). The refusal
///   therefore does not set `unmodeled`, exactly as ALIAS-LOCALS's obligations
///   do not — the same recorded `ALIAS-LOCALS-EXIT-CUSTODY` boundary, since a
///   read changes no site's disposition.
///
/// The published claim is the existing `UnknownAlias` naming the actual. No
/// diagnostic code is added, changed or downgraded, and the rule can only turn
/// `Safe` into `Unknown`.
/// Card **SCALAR-ROUTE-EXIT-EDGE**: report each loop header whose exit edge the
/// value route called infeasible and the work list retained anyway.
///
/// Read from the **settled** incoming states, exactly as
/// [`require_live_borrowed_actuals`] is and for the same reason: the arm is
/// reached on intermediate iterates of a header whose fixed point later widens
/// the deciding binding to `unknown` (a body that writes the scalar takes
/// `ForgetScalar`, and `AbstractState::join`'s `(Some, None)` arm then makes it
/// `unknown`), so a diagnostic emitted inside the work list would depend on the
/// work-list schedule — the hazard constraint 6 records.
///
/// A `BranchOnNull` node's transfer function is empty and it is never a release
/// site, so its settled incoming state *is* the state the edge was refined
/// from; the probe below therefore asks exactly the question the work list
/// asked, on the state the fixed point settled at.
pub(super) fn report_retained_loop_exit_edges(
    cfg: &LegacyCfg,
    incoming: &[Option<AbstractState>],
    kinds: &BTreeMap<usize, ResourceKind>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        // An unreached header supports no claim in either direction.
        let (Some(edge), Some(state)) = (node.loop_exit_edge, incoming[node_id].as_ref()) else {
            continue;
        };
        let mut probe = state.clone();
        if matches!(
            refine_edge(&node.instruction, edge, &mut probe, kinds),
            Some((_, PointerRefinement::Infeasible))
        ) {
            diagnostics.insert(LegacyDiagnostic {
                function: cfg.function.clone(),
                line: node.line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: LOOP_EXIT_EDGE_RETAINED.to_owned(),
                },
            });
        }
    }
}

/// Card **SCALAR-ROUTE-BACK-EDGE-UNDEFENDED**: whether a loop header's
/// body/back edge (`edge != exit_edge`) must be retained when
/// `refine_pointer_null` answers `Infeasible` for `source`.
///
/// Returns `false` for non-loop branches (`loop_exit_edge.is_none()`) and for
/// the exit edge itself (handled unconditionally by `SCALAR-ROUTE-EXIT-EDGE`).
///
/// For a loop header's body edge, pruning from a modelled value is only
/// permitted when `source` is proved loop-invariant across the loop body:
/// 1. `source` is in `cfg.conditional_names` (unshadowed automatic local,
///    never address-taken, not a formal parameter or static/global object;
///    `volatile` objects are also stripped by CG15 `settle_volatile`).
/// 2. Every CFG node reachable from `body_entry` without passing through
///    `header_id` or `exit_target` has an instruction provably non-mutating
///    for `source` (no write/forget/clear/rebind of `source`, and no `Unknown`
///    or unmodeled fallback-bearing instruction that could spare a write to
///    `source`). When the edge assumes `source` non-null, it was called
///    infeasible because `source` is null, so a modelled `Clear` of `source`
///    (`do { free(p); p = 0; } while (p && n)`) also keeps the deciding fact
///    (`QCore.ScalarRouteBackEdge.a_clearing_body_never_takes_the_non_null_edge`).
///
/// Purely static on `cfg`, so retaining the edge is monotone and keeps the
/// fixed point order-independent (constraint 6).
pub(super) fn loop_body_edge_retained(
    cfg: &LegacyCfg,
    header_id: usize,
    edge: usize,
    source: &str,
) -> bool {
    let node = &cfg.nodes[header_id];
    let Some(exit_edge) = node.loop_exit_edge else {
        return false;
    };
    if edge == exit_edge {
        return false;
    }
    if !cfg.conditional_names.contains(source) {
        return true;
    }
    let Some(&body_entry) = node.successors.get(edge) else {
        return true;
    };
    let edge_assumes_non_null = matches!(
        &node.instruction,
        LegacyInstruction::BranchOnNull { true_is_null, .. } if (edge == 0) != *true_is_null
    );
    let exit_target = node.successors.get(exit_edge).copied();
    let mut seen = BTreeSet::new();
    let mut work = vec![body_entry];
    while let Some(curr) = work.pop() {
        if curr == header_id || Some(curr) == exit_target || !seen.insert(curr) {
            continue;
        }
        let instruction = &cfg.nodes[curr].instruction;
        let keeps_null = edge_assumes_non_null
            && matches!(
                instruction,
                LegacyInstruction::Clear { destination } if destination == source
            );
        if !keeps_null && !instruction_preserves_loop_condition_var(instruction, source) {
            return true;
        }
        for &succ in &cfg.nodes[curr].successors {
            if succ != header_id && Some(succ) != exit_target && !seen.contains(&succ) {
                work.push(succ);
            }
        }
    }
    false
}

fn instruction_preserves_loop_condition_var(instruction: &LegacyInstruction, source: &str) -> bool {
    use LegacyInstruction::*;
    match instruction {
        NoOp
        | Release { .. }
        | Escape { .. }
        | EscapeIfOwned { .. }
        | BranchOnNull { .. }
        | BranchOnValidity { .. }
        | BranchOnResult { .. }
        | BranchOnDistinct { .. }
        | CountedLoopHeader { .. }
        | CountedLoopEntry { .. }
        | ArgumentReads { .. }
        | CellProtocolStep { .. }
        | ScalarMemberStore { .. }
        | AggregateStore { .. }
        | ExactFormalReturn { .. }
        | DerivedMemberReturn { .. } => true,

        Acquire { destination, .. }
        | Alias { destination, .. }
        | Clear { destination }
        | ForgetScalar { destination }
        | OpaqueValue { destination, .. }
        | VaArgPointer { destination }
        | PointerStep { destination, .. }
        | InteriorMoveOut { destination, .. } => destination != source,

        MoveOut {
            destination,
            fallback,
            ..
        } => destination != source && instruction_preserves_loop_condition_var(fallback, source),

        BranchOnElementNull { fallback, .. } => {
            instruction_preserves_loop_condition_var(fallback, source)
        }

        ContractCall { destination, .. } => destination.as_deref() != Some(source),

        IndirectScalarAccess {
            destination, frame, ..
        } => destination.as_deref() != Some(source) && frame.is_none(),

        CountedLoopStep { index } | DecrementLoopHeader { index, .. } => index != source,

        // Fail-closed: refused / unmodeled instructions, indirect stores with
        // fallbacks, and callback calls cannot be proved to preserve `source`
        // (constraint 10a's `Sparing` completeness is not assumed).
        Unknown { .. }
        | ElementStore { .. }
        | ElementRelease { .. }
        | SubObjectStore { .. }
        | PointerStore { .. }
        | SelfInitCall { .. }
        | TrackedSelfInit { .. }
        | OffsetReturn { .. }
        | CallbackFormalCall { .. } => false,
    }
}

/// Card **SCALAR-ROUTE-BACK-EDGE-UNDEFENDED**: report each loop header whose
/// body/back edge the value route called infeasible and the work list retained
/// because the condition variable is not proved loop-invariant across the loop
/// body. Read from the settled incoming states (constraint 6).
pub(super) fn report_retained_loop_body_edges(
    cfg: &LegacyCfg,
    incoming: &[Option<AbstractState>],
    kinds: &BTreeMap<usize, ResourceKind>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        let (Some(exit_edge), Some(state)) = (node.loop_exit_edge, incoming[node_id].as_ref())
        else {
            continue;
        };
        for edge in 0..node.successors.len() {
            if edge == exit_edge {
                continue;
            }
            let mut probe = state.clone();
            if let Some((source, PointerRefinement::Infeasible)) =
                refine_edge(&node.instruction, edge, &mut probe, kinds)
                && loop_body_edge_retained(cfg, node_id, edge, source)
            {
                diagnostics.insert(LegacyDiagnostic {
                    function: cfg.function.clone(),
                    line: node.line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: LOOP_BODY_EDGE_RETAINED.to_owned(),
                    },
                });
            }
        }
    }
}

/// Card W43-LIBC-RESULT-ALIAS: the derived-pointer violation candidates, read
/// from the settled incoming states.
///
/// A *use* is an actual at any declared position of a contracted call (its
/// admitted nested calls included) other than an `Out` slot, which the call
/// writes rather than reads, and a released or returned place. Only a binding
/// that is derived on every reaching path and resolves to exactly one identity
/// is examined; every other binding supports no claim and keeps whatever
/// answer the transfer function already gave it.
///
/// * The identity carries the `RELEASED` bit: the base was released on some
///   path reaching this use, so the derived value is indeterminate there —
///   `UseAfterRelease`. This is the `DoubleRelease` reading of the same bit.
/// * Otherwise, an interior pointer handed to a release — `InvalidRelease`.
///
/// Nothing here changes a state; it only reports.
pub(super) fn report_derived_pointer_violations(
    cfg: &LegacyCfg,
    incoming: &[Option<AbstractState>],
    acquisition_lines: &BTreeMap<usize, usize>,
    owners: &CollectionOwners<'_>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        let Some(state) = incoming[node_id].as_ref() else {
            continue;
        };
        let mut uses: Vec<(ResourceParameterMode, &str)> = Vec::new();
        match element_call_view(node, state, owners) {
            LegacyInstruction::ContractCall {
                arguments,
                contract,
                nested,
                ..
            } => {
                let calls = std::iter::once((arguments, contract)).chain(
                    nested
                        .iter()
                        .map(|nested| (&nested.arguments, &nested.contract)),
                );
                for (arguments, contract) in calls {
                    for (mode, argument) in contract.parameters.iter().zip(arguments) {
                        if matches!(mode, ResourceParameterMode::Out { .. }) {
                            continue;
                        }
                        if let Some(place) = argument.as_deref() {
                            uses.push((*mode, place));
                        }
                    }
                }
            }
            LegacyInstruction::Release { source } => {
                uses.push((ResourceParameterMode::Released { nullable: false }, source));
            }
            LegacyInstruction::Escape { source } | LegacyInstruction::EscapeIfOwned { source } => {
                uses.push((ResourceParameterMode::Consumed { nullable: true }, source));
            }
            _ => continue,
        }
        for (mode, place) in uses {
            if let Some(binding) = state.multi_parent_borrows.get(place) {
                // Card U13 / AA1 (§C04.15.2 / §C04.33): a multi-parent
                // borrowed view is invalidated as soon as ANY candidate parent
                // is released (`UseAfterRelease`, `Unsafe`) or becomes
                // non-live/unknown (`UnknownAlias`, `Unknown`). Direct release
                // is reported by `derived_custody_refusal` as `InvalidRelease`.
                if !matches!(
                    mode,
                    ResourceParameterMode::Released { .. }
                        | ResourceParameterMode::ReleasedIfHeap { .. }
                ) {
                    if let Some(&released_site) = binding.parent_sites.iter().find(|site| {
                        state.resources.get(site).copied().unwrap_or(0) & RELEASED != 0
                    }) {
                        diagnostics.insert(LegacyDiagnostic {
                            function: cfg.function.clone(),
                            line: node.line,
                            kind: LegacyDiagnosticKind::UseAfterRelease {
                                acquisition_line: acquisition_line(
                                    acquisition_lines,
                                    released_site,
                                ),
                            },
                        });
                    } else if binding.has_unknown_parent
                        || binding.parent_sites.is_empty()
                        || binding.parent_sites.iter().any(|site| {
                            state.unresolved_effect_sites.contains(site)
                                || state.resources.get(site).copied().unwrap_or(0) & LIVE == 0
                        })
                    {
                        diagnostics.insert(LegacyDiagnostic {
                            function: cfg.function.clone(),
                            line: node.line,
                            kind: LegacyDiagnosticKind::UnknownAlias {
                                variable: place.to_owned(),
                            },
                        });
                    }
                }
                continue;
            }
            let Some(pointer) = state.pointers.get(place) else {
                continue;
            };
            if !matches!(pointer.derivation, Derivation::Derived { .. })
                || pointer.unknown
                || pointer.targets.len() != 1
            {
                continue;
            }
            let Some(site) = pointer.targets.first().copied() else {
                continue;
            };
            let Some(status) = state.resources.get(&site).copied() else {
                continue;
            };
            let kind = if status & RELEASED != 0
                && matches!(
                    pointer.derivation,
                    Derivation::Derived {
                        extent: DerivedExtent::Borrowed,
                        ..
                    }
                ) {
                if state.arena_borrowed.contains_key(place) {
                    // Card U3 (§C04.24): using an arena-borrowed handle after
                    // its arena is destroyed is `Unsafe` (`UseAfterRelease`),
                    // matching `QCore.ArenaConditionalReturn.nonnull_arm_use_after_arena_destroy_is_refused`.
                    LegacyDiagnosticKind::UseAfterRelease {
                        acquisition_line: acquisition_line(acquisition_lines, site),
                    }
                } else {
                    // Card SLOT-MOVE-AND-INTERIOR-BORROW (rule 12y): a borrow its
                    // parent's release ended is refused, never accused.
                    LegacyDiagnosticKind::UnknownAlias {
                        variable: place.to_owned(),
                    }
                }
            } else if status & RELEASED != 0 {
                LegacyDiagnosticKind::UseAfterRelease {
                    acquisition_line: acquisition_line(acquisition_lines, site),
                }
            } else if derived_release_is_accusable(mode, pointer) {
                LegacyDiagnosticKind::InvalidRelease {
                    acquisition_line: acquisition_line(acquisition_lines, site),
                }
            } else {
                continue;
            };
            diagnostics.insert(LegacyDiagnostic {
                function: cfg.function.clone(),
                line: node.line,
                kind,
            });
        }
    }
}

/// Card **W43-INDIRECT-ACCESS-GENERAL**: a typed scalar access whose base is
/// settled on exactly one identity that was released on some path reaching
/// it is a `use_after_release` violation candidate — the reading
/// [`report_derived_pointer_violations`] and `DoubleRelease` give the same
/// bit. Read from the **settled** states (constraint 6), and never through a
/// site under an unresolved effect, whose fate the projection declined to
/// commit to. It only reports; the transfer has already refused the access.
pub(super) fn report_indirect_scalar_violations(
    cfg: &LegacyCfg,
    incoming: &[Option<AbstractState>],
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        let Some(state) = incoming[node_id].as_ref() else {
            continue;
        };
        let bases: Vec<&str> = match &node.instruction {
            LegacyInstruction::IndirectScalarAccess { bases, .. } => {
                bases.iter().map(String::as_str).collect()
            }
            LegacyInstruction::PointerStep { source, .. } => vec![source.as_str()],
            _ => continue,
        };
        for base in bases {
            if let Some(binding) = state.multi_parent_borrows.get(base) {
                if let Some(&released_site) = binding
                    .parent_sites
                    .iter()
                    .find(|site| state.resources.get(site).copied().unwrap_or(0) & RELEASED != 0)
                {
                    diagnostics.insert(LegacyDiagnostic {
                        function: cfg.function.clone(),
                        line: node.line,
                        kind: LegacyDiagnosticKind::UseAfterRelease {
                            acquisition_line: acquisition_line(acquisition_lines, released_site),
                        },
                    });
                } else if binding.has_unknown_parent
                    || binding.parent_sites.is_empty()
                    || binding.parent_sites.iter().any(|site| {
                        state.unresolved_effect_sites.contains(site)
                            || state.resources.get(site).copied().unwrap_or(0) & LIVE == 0
                    })
                {
                    diagnostics.insert(LegacyDiagnostic {
                        function: cfg.function.clone(),
                        line: node.line,
                        kind: LegacyDiagnosticKind::UnknownAlias {
                            variable: base.to_owned(),
                        },
                    });
                }
                continue;
            }
            let Some(pointer) = state.pointers.get(base) else {
                continue;
            };
            if pointer.unknown || pointer.targets.len() != 1 {
                continue;
            }
            let Some(site) = pointer.targets.first().copied() else {
                continue;
            };
            if state.unresolved_effect_sites.contains(&site)
                && !state.directly_released_unresolved_sites.contains(&site)
            {
                continue;
            }
            let Some(status) = state.resources.get(&site).copied() else {
                continue;
            };
            if status & RELEASED != 0 {
                // Card SLOT-MOVE-AND-INTERIOR-BORROW (rule 12y): through a
                // borrow, refused, never accused.
                let kind = if matches!(
                    pointer.derivation,
                    Derivation::Derived {
                        extent: DerivedExtent::Borrowed,
                        ..
                    }
                ) {
                    LegacyDiagnosticKind::UnknownAlias {
                        variable: base.to_owned(),
                    }
                } else {
                    LegacyDiagnosticKind::UseAfterRelease {
                        acquisition_line: acquisition_line(acquisition_lines, site),
                    }
                };
                diagnostics.insert(LegacyDiagnostic {
                    function: cfg.function.clone(),
                    line: node.line,
                    kind,
                });
            }
        }
    }
}

pub(super) fn require_live_borrowed_actuals(
    cfg: &LegacyCfg,
    incoming: &[Option<AbstractState>],
    owners: &CollectionOwners<'_>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        // An unreached node supports no claim in either direction.
        let Some(state) = incoming[node_id].as_ref() else {
            continue;
        };
        let LegacyInstruction::ContractCall {
            arguments,
            contract,
            nested,
            ..
        } = element_call_view(node, state, owners)
        else {
            continue;
        };
        // Card CONSTRUCTOR-RESIDUALS, a fail-closed repair of a **pre-existing**
        // hole this card's own subject made reachable, and measured at the base
        // tree before any of this card's rules existed.
        //
        // Card O04-TRACE's admitted nested call carries its own modeled
        // actuals, and card BORROW-LIVENESS's precondition only ever looked at
        // the enclosing `ContractCall`'s. So
        //
        // ```c
        // s_close(h); s_note(s_label(h));      /* base: Safe, no diagnostic  */
        // s_close(h); s_label(h);              /* base: Unknown, UnknownAlias */
        // ```
        //
        // answered differently for the same released identity at the same
        // declared `Borrowed` mode, purely because one of them was nested. The
        // nested call's declared effects are the identity on the abstract state
        // (premises N6/N7), which is exactly why its *reads* need the same
        // precondition and get no other channel to raise it: `transfer` applies
        // its effects and produces nothing.
        //
        // Both are examined against the **same settled pre-state**, which is
        // sound in the ordering sense for the same reason O04-TRACE composes
        // them at all: an admitted nested call changes nothing, so the state
        // entering the nested call and the state entering the outer call are
        // the same state.
        let calls = std::iter::once((arguments, contract)).chain(
            nested
                .iter()
                .map(|nested| (&nested.arguments, &nested.contract)),
        );
        for (arguments, contract) in calls {
            // Card BORROW-RESIDUALS (`BORROW-LIVENESS-PRESTATE`): what this call's
            // own declared effects destroy, resolved once against the same settled
            // pre-state. Only `Released` destroys, exactly as only the `RELEASED`
            // bit does in `borrow_liveness::custody_definitely_ended`; `Consumed`,
            // `Stored` and `Removed` move or detach custody, and `Out` writes a
            // slot.
            let destroying = contract
                .parameters
                .iter()
                .enumerate()
                .map(|(index, mode)| {
                    matches!(
                        mode,
                        ResourceParameterMode::Released { .. }
                            | ResourceParameterMode::ReleasedIfHeap { .. }
                    )
                    .then(|| arguments.get(index).and_then(Option::as_deref))
                    .flatten()
                    .and_then(|place| state.pointers.get(place))
                    .map(denote_pointer)
                })
                .collect::<Vec<_>>();
            for (index, mode) in contract.parameters.iter().enumerate() {
                if !matches!(mode, ResourceParameterMode::Borrowed) {
                    continue;
                }
                let Some(source) = arguments.get(index).and_then(Option::as_deref) else {
                    continue;
                };
                let denotation = state.pointers.get(source).map(denote_pointer);
                // The path rule, on plain names only: a composite place carries
                // O04-READ-BOUND's and O04-B09B10's strictly stronger `LIVE`
                // requirement in this same pre-state (`BORROW-LIVENESS-PLACES`).
                let path_refuses = crate::may_alias::place_root(source) == Some(source)
                    && crate::borrow_liveness::borrowed_actual_liveness(
                        crate::borrow_liveness::BorrowSite {
                            denotation,
                            resources: &state.resources,
                            unresolved: &state.unresolved_effect_sites,
                        },
                    ) == crate::borrow_liveness::BorrowLiveness::DefinitelyNotLive;
                // The same-call rule, on every place the projection settled: no
                // other channel asks this call's own effects about its own reads,
                // so there is nothing here to duplicate.
                let call_refuses = crate::borrow_liveness::borrow_destroyed_by_this_call(
                    crate::borrow_liveness::SameCallSite {
                        borrowed: denotation,
                        destroying: &destroying,
                    },
                ) == crate::borrow_liveness::SameCallBorrow::DestroyedByThisCall;
                if path_refuses || call_refuses {
                    diagnostics.insert(LegacyDiagnostic {
                        function: cfg.function.clone(),
                        line: node.line,
                        kind: LegacyDiagnosticKind::UnknownAlias {
                            variable: source.to_owned(),
                        },
                    });
                }
            }
        }
    }
}

/// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: the call a settled-state pass
/// must examine at `node` — an element store's inner call when its array
/// resolved (so the call ran), and otherwise the node's own instruction.
pub(super) fn element_call_view<'a>(
    node: &'a LegacyCfgNode,
    state: &AbstractState,
    owners: &CollectionOwners<'_>,
) -> &'a LegacyInstruction {
    match &node.instruction {
        LegacyInstruction::ElementStore {
            base,
            call: Some(call),
            ..
        } if owners.owner(state, base).is_some() => call,
        // Card W45-SUB-OBJECT-STORES: a stored call runs once its bases pass.
        LegacyInstruction::SubObjectStore {
            value: sub_object_store::StoredValue::Call(call),
            ..
        } if sub_object_store::call_runs(&node.instruction, state) => call,
        other => other,
    }
}

/// One tracked pointer's binding, as [`crate::may_alias::Denotation`] reads it.
///
/// Borrowed rather than copied, so that neither of the two read-only decisions
/// above can reach a mutable projection state.
pub(super) fn denote_pointer(pointer: &AbstractPointer) -> crate::may_alias::Denotation<'_> {
    crate::may_alias::Denotation {
        targets: &pointer.targets,
        unknown: pointer.unknown,
        may_be_null: pointer.may_be_null,
    }
}

pub(super) fn classify_diagnostics(diagnostics: &[LegacyDiagnostic]) -> AnalysisStatus {
    // Card W45-USER-CONTRACT-PLUGINS: the fold of each diagnostic's verdict.
    verdict::classify(diagnostics)
}

/// Card **W43-INDEXED-RESOURCE-COLLECTIONS** &
/// **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: what decides a
/// collection's owner:
///
/// * a fixed-size automatic collection array (`T *a[N]` or `int fds[N]`) with
///   frame lifetime ([`CollectionOwner::AutomaticArray`]), or
/// * `resolved_aggregate_owner` (one known, non-null, live identity this body
///   acquired, not a caller's) of **heap** kind ([`CollectionOwner::HeapSite`]).
pub(super) struct CollectionOwners<'a> {
    pub(super) caller_sites: &'a BTreeSet<usize>,
    pub(super) kinds: &'a BTreeMap<usize, ResourceKind>,
    pub(super) automatic_arrays: &'a BTreeSet<String>,
}

impl CollectionOwners<'_> {
    pub(super) fn owner(
        &self,
        state: &AbstractState,
        base: &str,
    ) -> Option<crate::indexed_collection::CollectionOwner> {
        if self.automatic_arrays.contains(base) {
            return Some(crate::indexed_collection::CollectionOwner::AutomaticArray(
                base.to_owned(),
            ));
        }
        resolved_aggregate_owner(state, base, self.caller_sites)
            .filter(|site| kind_of(self.kinds, *site).is_heap())
            .map(crate::indexed_collection::CollectionOwner::HeapSite)
    }
}

impl TransferContext<'_> {
    pub(super) fn collection_owners(&self) -> CollectionOwners<'_> {
        CollectionOwners {
            caller_sites: &self.caller_sites,
            kinds: &self.site_kinds,
            automatic_arrays: &self.automatic_collection_arrays,
        }
    }
}

/// The parts of the contract in force that the transfer function consults.
///
/// Both fields default to the most conservative setting, which is what the
/// contract-free analysis uses: no store through a pointer is modeled, and a
/// returned place may not be null. A contract only ever *adds* permissions
/// here, and every permission it adds is re-checked at the exits.
#[derive(Default)]
pub(super) struct TransferContext<'a> {
    pub(super) allow_self_init_frame: bool,
    /// No new link state is carried by functions without a checked call.
    pub(super) lookup_tracking: bool,
    pub(super) lookup_pointer_records: BTreeMap<String, String>,
    /// Out-parameter slots the contract in force declares. A store to any
    /// other indirect place stays unmodeled.
    pub(super) sanctioned: BTreeSet<&'a str>,
    /// Whether the contract's result mode obliges callers to null-check.
    pub(super) result_nullable: bool,
    /// Card **CG10-UNTRACKED-ALIAS-RETURN**: whether the function's contract in
    /// force claims an owned-return custody result.
    pub(super) owned_return_contract: bool,
    /// Card **NULLABLE-LAZY-CONSTRUCTOR-IN-LOOP** (rule 74d): the formals the
    /// entry's contract names ([`EntryCustody::parameter_names`]); empty for
    /// the contract-free run. A returned formal keeps the identity refusal the
    /// summary search reads (`bind_unresolved_formals`).
    pub(super) formal_names: BTreeSet<String>,
    /// Sites the *caller* holds at entry. An aggregate store never targets one
    /// of these: a transfer into a caller-owned aggregate is invisible at the
    /// call site and is refused rather than modeled (O00 blocker B08).
    pub(super) caller_sites: BTreeSet<usize>,
    /// Card **SCALAR-POINTEE-COMBINED** (rule 5f): those sites and the
    /// [`adopted_sites`]: no may-alias provenance rests on one.
    pub(super) not_new: BTreeSet<usize>,
    /// Card **SCALAR-POINTEE-COMBINED** (rule 5f): set when a read is let
    /// through on [`super::owned_members::PREMISE`].
    pub(super) owned_members_used: std::cell::Cell<bool>,
    /// Card **CTWIN-PUBLISH**: the destinations whose object outlives the call.
    /// Storing an identity *this body* holds into one of them is a publication
    /// the projection does not model, and is refused; see
    /// [`reject_publication`].
    pub(super) publications: PublicationFacts,
    /// Card **W43-RESULT-ALIAS-RETURNED**: the name-only sites of the formals
    /// a derived result may be derived from ([`EntryCustody::derived_bases`]).
    /// Returning a derived binding over one of them escapes nothing.
    pub(super) derived_bases: BTreeSet<usize>,
    pub(super) exact_return_bases: BTreeMap<usize, usize>,
    /// Card **W43-INDEX-TRAVERSAL**: the declared scalar and pointer names a
    /// copy from an unbound source is read against.
    pub(super) traversal: TraversalNames,
    /// Card **THREAD-LOCAL-CUSTODY-FREE-READ** (rule 54): the thread-local
    /// objects and their copies a copy from an unbound source is read against.
    pub(super) thread_local_reads: crate::thread_local_read::ThreadLocalReads,
    /// Card **W43-DESCRIPTOR-RESOURCE-TRACKING**: the kind of every non-heap
    /// site this analysis can hold, the CFG's produced sites and the entry
    /// custody's formal sites together. A site absent here is heap.
    pub(super) site_kinds: BTreeMap<usize, ResourceKind>,
    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: the scalar names this CFG's
    /// element operations and counted loops read. Empty in every function
    /// with none, so no other function's state gains a fact.
    pub(super) collection_names: BTreeSet<String>,
    /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: fixed-size
    /// automatic collection arrays (`T *a[N]` or `int fds[N]`) with frame
    /// lifetime.
    pub(super) automatic_collection_arrays: BTreeSet<String>,
    /// Card **DETACH-RESULT-WRAPPER-COMPOSITION** (rule 33): the selection
    /// entry's facts; `None` in every other analysis.
    pub(super) selection: Option<selection_route::SelectionEntry>,
    /// Card **CELL-PROTOCOL-RELEASE-WINDOW-FRAMES** (rule 38g): the CFG's
    /// callee frame standings; empty (every frame absent) elsewhere.
    pub(super) cell_frames: super::cell_frames_route::CellFrames,
    pub(super) new_record_guards: super::descriptor_cells_route::NewRecordGuards,
    /// Card **OUT-PARAMETER-SCALAR-FRAME-PREMISE** (rule 11r(7)): the out
    /// slots a typed scalar store through another out formal spares under the
    /// listed `effective-type:` premise; `None` in every analysis rule
    /// 11r(6)'s premised routes did not open.
    pub(super) effective_type: Option<crate::legacy_summary::effective_type::Frame>,
    /// Card **OUT-SLOT-CALL-WRITE-ALIASING** (rule 11r(8)): the calls that
    /// may write caller memory, which poison every bound sanctioned out slot;
    /// `None` in an analysis that sanctions no slot.
    pub(super) out_slot_call_write: Option<out_slot_call_write::Frame>,
    /// Card OUT-SLOT-CALL-GLOBAL-REACH-PREMISE-LISTING (rule 11ra): set when
    /// a bound sanctioned out slot survives a call resting on `P-BORROW-FRAME`
    /// for out slots.
    pub(super) out_slot_borrow_frame_used: std::cell::Cell<bool>,
    /// Card **R130-CFL-ARENA-EXT** (rule 111): the CFG's owned-unless callees
    /// with their selecting positions; empty elsewhere.
    pub(super) owned_unless: BTreeMap<String, usize>,
    pub(super) helper_adoptions:
        BTreeMap<String, Vec<qcore_schemas::helper_adoption::HelperAdoptionMember>>,
    /// Card **R135-2** (rule 118): pointer roots eligible for rule 11d's
    /// bound-untracked premise in `ScalarMemberStore` and
    /// `ContractCall::aggregate_addresses`.
    pub(super) bound_untracked_roots: BTreeSet<String>,
    /// Card **CB-2** (rule 11qc): the sites each correlated second test's
    /// false edge drops ([`correlated_guard_route::prunes`]); empty
    /// elsewhere.
    pub(super) correlated_prunes: BTreeMap<LegacyNodeId, BTreeSet<usize>>,
    /// Card **AG1-FORMAL-ARRAY-ELEMENTS-RELEASED**: admitted formal-array
    /// element release and guarding null-branch node IDs.
    pub(super) formal_array_element_releases:
        crate::formal_array_element_release::FormalArrayElementReleases,
    /// Card **W45-MEMBER-RELEASE-CHAINS**: formal roots of admitted
    /// member-release chains (and their pointer-chain null tests), keyed by
    /// node line, so a formal root seeded as a live `caller_site` during W4
    /// destructor summary derivation reads its unbound, unlinked, non-null
    /// intermediate links as untracked.
    pub(super) member_release_chain_roots: BTreeMap<usize, BTreeSet<String>>,
    /// Card **W45-PLUGIN-LINK-CFG-PREMISE**: contract names actually applied
    /// during CFG transfer of this function.
    pub(super) applied_contracts: std::cell::RefCell<BTreeSet<String>>,
}

impl TransferContext<'_> {
    pub(super) fn record_applied_contract(&self, name: &str) {
        self.applied_contracts.borrow_mut().insert(name.to_owned());
    }
}

/// The kind of `site` under `kinds`: heap unless recorded otherwise.
pub(super) fn kind_of(kinds: &BTreeMap<usize, ResourceKind>, site: usize) -> ResourceKind {
    // Card CG04-LOOP-SITE-GENERATIONS: every generation of a site has its kind.
    kinds
        .get(&crate::loop_generations::base(site))
        .copied()
        .unwrap_or_default()
}

/// Card W43-DESCRIPTOR-RESOURCE-TRACKING: whether `place` is bound here to at
/// least one identity carried by an integer. Such a value is custody, not
/// data, whatever its declared C type.
pub(super) fn carries_integer_identity(
    state: &AbstractState,
    place: &str,
    kinds: &BTreeMap<usize, ResourceKind>,
) -> bool {
    state.pointers.get(place).is_some_and(|pointer| {
        pointer
            .targets
            .iter()
            .any(|site| kind_of(kinds, *site).is_integer())
    })
}

/// The scalar names a CFG's element operations and counted loops read.
pub(super) fn collection_names(cfg: &LegacyCfg) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for node in &cfg.nodes {
        match &node.instruction {
            LegacyInstruction::ElementStore { index, .. }
            | LegacyInstruction::ElementRelease { index, .. }
            | LegacyInstruction::BranchOnElementNull { index, .. } => {
                names.extend(index.name().map(str::to_owned));
            }
            LegacyInstruction::CountedLoopHeader { index, bound, .. } => {
                names.insert(index.clone());
                names.extend(bound.name().map(str::to_owned));
            }
            LegacyInstruction::CountedLoopStep { index }
            | LegacyInstruction::CountedLoopEntry { index, .. }
            | LegacyInstruction::DecrementLoopHeader { index, .. } => {
                names.insert(index.clone());
            }
            _ => {}
        }
    }
    names
}

pub(super) fn analyze_cfg(cfg: LegacyCfg) -> LegacyFunctionSummary {
    analyze_cfg_with_entry(cfg, &EntryCustody::default()).0
}

pub(crate) fn analyze_cfg_with_entry(
    cfg: LegacyCfg,
    entry_custody: &EntryCustody,
) -> (LegacyFunctionSummary, Vec<ExitObservation>) {
    // Card NULL-SAFETY-PROPERTY (rule 14n): the null premises this analysis
    // relies on are its summary's, whatever route publishes it.
    let ((mut summary, observations), premises) =
        crate::null_premise::collecting(|| analyze_cfg_with_entry_collected(cfg, entry_custody));
    summary.null_premises = premises;
    (summary, observations)
}

/// Bisimulation-preserving tail duplication of a single-entry `cleanup:`
/// epilogue when an analysis sanctions out-parameter slots (`*out`): separates
/// the fallthrough path into `cleanup:` (typically the success path holding a
/// live non-null allocation in `*out`) from `goto cleanup;` error jumps
/// (typically holding `NULL` in `*out`), so the two exit dispositions are
/// observed without losing path sensitivity at the shared epilogue join.
fn split_sanctioned_cleanup_tail(cfg: &mut LegacyCfg, has_sanctioned: bool) {
    if !has_sanctioned || cfg.nodes.len() > 512 {
        return;
    }
    let count = cfg.nodes.len();
    let mut predecessors = vec![Vec::<usize>::new(); count];
    for (id, node) in cfg.nodes.iter().enumerate() {
        for &succ in &node.successors {
            if succ < count {
                predecessors[succ].push(id);
            }
        }
    }
    let mut best: Option<(usize, BTreeSet<usize>, Vec<usize>)> = None;
    for c in 0..count {
        if c == cfg.entry {
            continue;
        }
        let mut tail = BTreeSet::new();
        let mut queue = VecDeque::from([c]);
        while let Some(id) = queue.pop_front() {
            if !tail.insert(id) {
                continue;
            }
            for &succ in &cfg.nodes[id].successors {
                if succ < count {
                    queue.push_back(succ);
                }
            }
        }
        if tail.len() < 2
            || tail.len() > 64
            || tail.contains(&cfg.entry)
            || !tail.iter().any(|&id| cfg.nodes[id].is_exit)
        {
            continue;
        }
        // Single-entry tail: no edge from outside `tail` enters any non-exit
        // node != `c` (a shared synthetic exit node may also be reached by
        // earlier `return` statements; cloning it leaves those edges intact).
        let single_entry = tail.iter().all(|&id| {
            id == c
                || cfg.nodes[id].is_exit
                || predecessors[id].iter().all(|pred| tail.contains(pred))
        });
        if !single_entry {
            continue;
        }
        let outside_preds: Vec<usize> = predecessors[c]
            .iter()
            .copied()
            .filter(|pred| !tail.contains(pred))
            .collect();
        if outside_preds.len() < 2 {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(_, best_tail, _)| tail.len() < best_tail.len())
        {
            best = Some((c, tail, outside_preds));
        }
    }
    let Some((c, tail, outside_preds)) = best else {
        return;
    };
    // Duplicate the tail for each incoming edge beyond the first (when
    // small), or for the highest-numbered predecessor otherwise.
    let to_split: Vec<usize> = if outside_preds.len() <= 8 && tail.len() <= 32 {
        outside_preds[1..].to_vec()
    } else {
        vec![*outside_preds.iter().max().unwrap()]
    };
    for split_pred in to_split {
        let mut remap = BTreeMap::new();
        for &id in &tail {
            let new_id = cfg.nodes.len();
            remap.insert(id, new_id);
            cfg.nodes.push(cfg.nodes[id].clone());
        }
        for (&old_id, &new_id) in &remap {
            let node = &mut cfg.nodes[new_id];
            for succ in &mut node.successors {
                if let Some(&mapped) = remap.get(succ) {
                    *succ = mapped;
                }
            }
            if let Some(step) = cfg.cell_tests.get(&old_id).cloned() {
                cfg.cell_tests.insert(new_id, step);
            }
            // Card CB-5 (rule 5h): a duplicated observation observes the same.
            if let Some(observation) = cfg.scalar_observations.get(&old_id).cloned() {
                cfg.scalar_observations.insert(new_id, observation);
            }
        }
        let new_c = remap[&c];
        for succ in &mut cfg.nodes[split_pred].successors {
            if *succ == c {
                *succ = new_c;
            }
        }
    }
}

fn analyze_cfg_with_entry_collected(
    mut cfg: LegacyCfg,
    entry_custody: &EntryCustody,
) -> (LegacyFunctionSummary, Vec<ExitObservation>) {
    split_sanctioned_cleanup_tail(&mut cfg, !entry_custody.sanctioned_places().is_empty());
    let context = TransferContext {
        allow_self_init_frame: entry_custody.allow_self_init_frame,
        lookup_tracking: cfg.nodes.iter().any(|node| node.lookup.is_some())
            || entry_custody.selection.is_some(),
        lookup_pointer_records: cfg
            .nodes
            .iter()
            .find_map(|node| {
                node.lookup
                    .as_ref()
                    .map(|lookup| lookup.pointer_records.clone())
            })
            .unwrap_or_default(),
        sanctioned: entry_custody.sanctioned_places(),
        result_nullable: entry_custody.result_nullable,
        owned_return_contract: entry_custody.owned_return_contract,
        formal_names: entry_custody
            .parameter_names
            .iter()
            .flatten()
            .cloned()
            .collect(),
        // A derived base's name-only site is caller-held too: no aggregate
        // store may target it (it also fails every live-identity check).
        caller_sites: entry_custody
            .parameter_sites
            .iter()
            .flatten()
            .copied()
            .chain(entry_custody.derived_bases.keys().copied())
            // Rule 33: the selected child belongs to the caller's parent.
            .chain(entry_custody.selection.as_ref().map(|s| s.phantom))
            .collect(),
        publications: cfg.publications.clone(),
        collection_names: collection_names(&cfg),
        automatic_collection_arrays: cfg.automatic_collection_arrays.clone(),
        derived_bases: entry_custody.derived_bases.keys().copied().collect(),
        exact_return_bases: entry_custody.derived_bases.clone(),
        selection: entry_custody.selection.clone(),
        cell_frames: cfg.cell_frames.clone(),
        new_record_guards: cfg.new_record_guards.clone(),
        effective_type: crate::legacy_summary::effective_type::frame(
            &cfg.function,
            &entry_custody.sanctioned_places(),
        ),
        out_slot_call_write: out_slot_call_write::frame(
            &cfg.function,
            &entry_custody.sanctioned_places(),
            cfg.nodes.iter().map(|node| (node.line, &node.instruction)),
        ),
        out_slot_borrow_frame_used: std::cell::Cell::new(false),
        not_new: BTreeSet::new(),
        owned_members_used: std::cell::Cell::new(false),
        traversal: cfg.traversal.clone(),
        thread_local_reads: cfg.thread_local_reads.clone(),
        site_kinds: descriptor_custody::site_kinds(cfg.nodes.iter().map(|node| &node.instruction))
            .into_iter()
            .chain(entry_custody.site_kinds.clone())
            .collect(),
        owned_unless: cfg.owned_unless.clone(),
        helper_adoptions: cfg.helper_adoptions.clone(),
        bound_untracked_roots: cfg.bound_untracked_roots.clone(),
        correlated_prunes: BTreeMap::new(),
        formal_array_element_releases: cfg.formal_array_element_releases.clone(),
        member_release_chain_roots: {
            let formal_names: BTreeSet<String> = entry_custody
                .parameter_names
                .iter()
                .flatten()
                .cloned()
                .collect();
            let mut roots = BTreeMap::<usize, BTreeSet<String>>::new();
            for node in &cfg.nodes {
                let LegacyInstruction::IndirectScalarAccess { bases, chains, .. } =
                    &node.instruction
                else {
                    continue;
                };
                if chains.is_empty() {
                    continue;
                }
                let feeds_member_release = matches!(
                    node.successors.as_slice(),
                    [next]
                        if matches!(
                            cfg.nodes.get(*next).map(|n| &n.instruction),
                            Some(LegacyInstruction::ArgumentReads { .. })
                        ) && cfg.nodes.get(*next).is_some_and(|arg_node| {
                            matches!(
                                arg_node.successors.as_slice(),
                                [call]
                                    if matches!(
                                        cfg.nodes.get(*call).map(|n| &n.instruction),
                                        Some(LegacyInstruction::ContractCall {
                                            member_release_actuals,
                                            ..
                                        }) if !member_release_actuals.is_empty()
                                    )
                            )
                        })
                );
                let formal_chain_branch = node.successors.len() == 2
                    && bases.len() == 1
                    && chains.len() == 1
                    && chains[0].dereferenced_root
                    && formal_names.contains(&chains[0].root);
                if feeds_member_release || formal_chain_branch {
                    for chain in chains {
                        if formal_names.contains(&chain.root) {
                            roots
                                .entry(node.line)
                                .or_default()
                                .insert(chain.root.clone());
                        }
                    }
                }
            }
            roots
        },
        applied_contracts: std::cell::RefCell::new(BTreeSet::new()),
    };
    // Card CB-2 (rule 11qc): G6 on the finished CFG, the caller's sites
    // excluded.
    let context = TransferContext {
        correlated_prunes: super::correlated_guard_route::prunes(&cfg, &context.caller_sites),
        ..context
    };
    // C02-P-ALIAS: computed once, before the custody work list starts, and only
    // read below. See [`alias_facts`].
    let alias = alias_facts(&cfg);
    let context = TransferContext {
        not_new: context
            .caller_sites
            .iter()
            .copied()
            .chain(adopted_sites(&cfg, &alias))
            .collect(),
        ..context
    };
    let joined = joined_provenance::derive(&cfg);
    // Card SUP07-REFUSED-TEST-ACCUSATION (rule 12e): provenance over the tie
    // names, derived only where they differ from the conditional names.
    let tie = refused_test::tie_facts(&cfg);
    let mut incoming = vec![None::<AbstractState>; cfg.nodes.len()];
    incoming[cfg.entry] = Some(widened_out_slot::entry_state(entry_custody, &context));
    let mut work = VecDeque::from([cfg.entry]);
    let mut diagnostics = BTreeSet::new();
    // Card PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE (rule 38c).
    super::cell_write_floor::report(&cfg, &mut diagnostics);
    // Card LOOP-REACQUISITION-LEAK-ACCUSATION (rule 42): earlier generations'
    // leak reports wait for the settled states.
    let mut deferred_leaks = loop_reacquisition_leak_route::Deferred::default();
    // Card NULLABLE-GUARDED-RELEASE (rule 74c): current-generation leak
    // reports wait for the settled exit.
    let mut held_leaks = settled_leak_route::Held::default();
    let mut steps = 0usize;
    let acquisition_lines = cfg
        .nodes
        .iter()
        .flat_map(|node| {
            instruction_produced_sites(&node.instruction)
                .into_iter()
                .map(|site| (site, node.line))
        })
        .chain(
            entry_custody
                .inout_slot_entry_lines
                .iter()
                .map(|(&site, &line)| (site, line)),
        )
        .collect::<BTreeMap<_, _>>();

    while let Some(node_id) = work.pop_front() {
        steps += 1;
        let Some(state) = incoming[node_id].clone() else {
            continue;
        };
        let node = &cfg.nodes[node_id];
        let mut local = BTreeSet::new();
        // Card CG04-LOOP-SITE-GENERATIONS: a re-acquisition shifts its site's
        // generations first, so every read below and the transfer see the
        // earlier generation under its own identity.
        let (state, shifted) = loop_generations_route::shift(
            &cfg.function,
            &cfg.pass_guarded_sites,
            node,
            state,
            &mut local,
        );
        let conditional_release = joined_provenance::release_site(node, &state, &joined[node_id]);
        // Card W44-LEAK-PIN-AUDIT: the live identities this statement hands
        // on, read from the state it runs in (`refused_operands`).
        let handed = refused_operands::read_sites(&state, &cfg.publications.line_reads, node);
        let handed_interior =
            refused_operands::read_interior(&state, &cfg.publications.line_reads, node);
        // Card R130-CFL-ARENA-EXT (rule 111): the statuses the arena's end
        // is read against.
        let watched = super::owned_unless::watch(&state);
        let before_flags = BeforeScalarFlags::capture(&state);
        let mut output = transfer(
            &cfg.function,
            node_id,
            node,
            state,
            &acquisition_lines,
            &context,
            &alias[node_id],
            &mut local,
        );
        update_nonzero_scalar_flags(
            node_id,
            node,
            &cfg.nonzero_scalar_writes,
            &before_flags,
            &mut output,
        );
        super::owned_unless::after_node(&cfg.function, node.line, watched, &mut output, &mut local);
        // A path that reached a refusal supports no per-exit custody claim.
        // Recorded before the local diagnostics are merged, so the flag tracks
        // *this* node rather than anything reported elsewhere in the function.
        joined_provenance::finish_release(conditional_release, &mut output, &local);
        refused_operands::apply(&mut output, &handed, &local);
        refused_operands::apply_interior(&mut output, &handed_interior, &local);
        loop_generations_route::settle_refused(&shifted, &mut output, &local);
        // Card B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED: partial triples stay a
        // subset of the links.
        field_link_join_route::prune(&mut output);
        output.unmodeled |= local.iter().any(is_path_poisoning);
        diagnostics.append(&mut local);
        if node.is_exit {
            let mut exempt = entry_custody.exempt_sites(&output);
            // Card CB-4-VTABLE-EXIT-RELEASE (rule 12t amended): an identity a
            // path holder retains is refused below, not accused.
            exempt.extend(retained_by_route::exit_withheld_sites(&output));
            report_leaks(
                node.line,
                &output,
                &acquisition_lines,
                &exempt,
                &mut deferred_leaks,
                &mut held_leaks,
                node_id,
            );
            // Card PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE (rule 38c):
            // after the leak reports, which an unread cell write discharges
            // nothing of.
            output.unmodeled |= !cfg.unread_cell_writes.is_empty();
            // Card CALLEE-RETENTION-CLASS1 (rule 12t).
            retained_by_route::report_exit(&cfg.function, node.line, &output, &mut diagnostics);
            // Card MK-EVENT-DESCRIPTOR-QUANT (rule 38).
            super::descriptor_cells_route::report_exit(
                &cfg.function,
                node.line,
                &output,
                &mut diagnostics,
            );
            // Card REFCOUNT-RESOURCE-KIND (rule 13b): what each family owes.
            reference_route::report_exit(
                &cfg.function,
                node.line,
                &output,
                &acquisition_lines,
                &mut diagnostics,
            );
            report_interior_exit(&cfg.function, node.line, &output, &mut diagnostics);
            report_ptr_handoff_exit(&cfg.function, node.line, &output, &mut diagnostics);
            report_callback_return_out_exit(&cfg.function, node.line, &output, &mut diagnostics);
            report_conditional_release_exit(&cfg.function, node.line, &output, &mut diagnostics);
            // Card R134-5 (rule 117): undecided in-out reallocated slot exits.
            if !entry_custody.inout_realloc_slots.is_empty() {
                super::inout_realloc_slot::report_exit(
                    &cfg.function,
                    node.line,
                    &entry_custody.inout_realloc_slots,
                    &output,
                    &mut diagnostics,
                );
            }
        }
        for (edge, &successor) in node.successors.iter().enumerate() {
            let mut edge_output = output.clone();
            // Card MK-EVENT-CELL-CROSS-FUNCTION (rule 38c): a guard test's
            // edge introduces what the protocol says on it.
            if let Some(step) = cfg.cell_tests.get(&node_id) {
                super::descriptor_cells_route::refine_protocol(step, edge, &mut edge_output);
            }
            // Card CB-2 (rule 11qc): a correlated second test's false edge.
            super::correlated_guard_route::refine(
                node_id,
                edge,
                &mut edge_output,
                &context.correlated_prunes,
            );
            refine_nonzero_flag_edge(
                node_id,
                &node.instruction,
                edge,
                &cfg.scalar_eq_one_branches,
                &mut edge_output,
            );
            // Card K5-LOOP-CARRIED-LOADED-DEREFERENCE: value-guard edge refinement.
            if !null_join_route::refine_value_guard_edge(
                node_id,
                edge,
                &cfg.value_guard_branches,
                &mut edge_output,
            ) && node.loop_exit_edge != Some(edge)
            {
                continue;
            }
            if let Some((source, refinement)) = refine_edge(
                &node.instruction,
                edge,
                &mut edge_output,
                &context.site_kinds,
            ) {
                // K5-LOCAL-ORIGIN-ALIASES hook (rule 77): begin
                let refinement = super::borrowed_path_local_route::guard_refinement(
                    refinement,
                    &node.instruction,
                    &output,
                    &context.traversal,
                );
                // K5-LOCAL-ORIGIN-ALIASES hook (rule 77): end
                match refinement {
                    // Card **SCALAR-ROUTE-EXIT-EDGE**. A loop header's exit
                    // edge is never removed, whatever the value route decides.
                    //
                    // `Infeasible` elsewhere is ordinary path sensitivity: an
                    // `if`'s two arms rejoin at the same continuation, so
                    // pruning one orphans nothing. A *loop header*'s two
                    // successors do not rejoin — everything after the loop
                    // hangs off this one edge — so deleting it leaves the exit
                    // node with no incoming state at all, `report_leaks` never
                    // runs there, and `classify_diagnostics` can return `Safe`
                    // for a body that leaks, double-releases or releases after
                    // escape *after* the loop. That is the direction invariant
                    // 1 forbids, and it was measured: see
                    // `crates/qcore-c-gateway/tests/constant_do_while.rs`.
                    //
                    // The deletion would be exact only if the loop really
                    // cannot terminate, and this route cannot know that. Its
                    // must-fact is a *modelled value*, not a token, so it rests
                    // on two premises the analyzer does not verify: that every
                    // write the body performs to the deciding name reaches the
                    // header as a forget, an opaque value or a poison
                    // (constraint 10a's `Sparing`, in a role 10a does not
                    // record), and that the object is not modified
                    // asynchronously — which is **false for a `volatile`
                    // object**, where C11 §5.1.2.3 lets `while (!flag) { }`
                    // terminate. Constraint 5a already forbids deciding
                    // control flow from a computed value; this is that rule
                    // applied to the one place that still did.
                    //
                    // The edge is therefore retained carrying the *unrefined*
                    // state, and the header reports `Unsupported`, so the
                    // function is `Unknown` rather than either a false `Safe`
                    // or a fabricated `Unsafe` about a path the model says it
                    // does not have. The sibling *back* edge is deliberately
                    // untouched (`SCALAR-ROUTE-BACK-EDGE-UNDEFENDED`): removing
                    // it deletes a loop body, which is what card
                    // `C-GATEWAY-CONSTANT-DO-WHILE` proved for a token, and it
                    // needs its own measured re-pin rather than being folded in
                    // here.
                    //
                    // The refusal itself is **not** reported here. This arm is
                    // reached on intermediate iterates of a header whose fixed
                    // point later widens the deciding binding to `unknown`, so a
                    // diagnostic emitted inside the work list would depend on
                    // the work-list schedule — constraint 6's recorded hazard.
                    // It is reported from the settled states by
                    // [`report_retained_loop_exit_edges`] instead, exactly as
                    // `require_live_borrowed_actuals` reads its must-fact.
                    // Retaining the edge is itself monotone, so the fixed point
                    // stays order-independent.
                    PointerRefinement::Infeasible
                        if node.loop_exit_edge == Some(edge)
                            || loop_body_edge_retained(&cfg, node_id, edge, source) =>
                    {
                        edge_output = output.clone();
                        edge_output.unmodeled = true;
                    }
                    PointerRefinement::Infeasible => continue,
                    PointerRefinement::Unknown => {
                        edge_output.unmodeled = true;
                        diagnostics.insert(LegacyDiagnostic {
                            function: cfg.function.clone(),
                            line: node.line,
                            kind: LegacyDiagnosticKind::UnknownAlias {
                                variable: source.to_owned(),
                            },
                        });
                        // Card SUP07-REFUSED-TEST-ACCUSATION (rule 12e): on
                        // the null edge, a site provenance ties to the tested
                        // name is NULL or absent; the refusal above stays.
                        refused_test::settle_absent_edge(
                            &node.instruction,
                            edge,
                            &output,
                            tie.as_ref().map_or(&joined[node_id], |tie| &tie[node_id]),
                            &mut edge_output,
                        );
                    }
                    PointerRefinement::Refined => {}
                }
            }
            // Card W43-INDEXED-RESOURCE-COLLECTIONS: an element null test
            // refines the tested element on each edge, and a counted loop's
            // header carries its bound into the body and its exit equation
            // out of the loop.
            if !refine_collection_edge(node, edge, &mut edge_output, &context.collection_owners()) {
                continue;
            }
            let changed = match &mut incoming[successor] {
                Some(current) => widened_out_slot::join_edge(current, &edge_output, &cfg, &context),
                slot @ None => {
                    *slot = Some(edge_output);
                    true
                }
            };
            if changed {
                work.push_back(successor);
            }
        }
    }

    // Card LOOP-REACQUISITION-LEAK-ACCUSATION (rule 42): publish every
    // deferred earlier-generation leak the settled refusal does not withdraw.
    deferred_leaks.settle(&cfg, &incoming, &mut diagnostics);
    // Card SETTLED-LEAK-JOINED-GENUINE-WITHDRAWN (rule 84), amended by card
    // SETTLED-LEAK-OTHER-REFUSAL-SCHEDULE: the reports rule 84 decides (an
    // identity a settled exit marks by any refusal beside an `Unknown` leaf),
    // read from the settled states before rule 74c's held reports.
    let replay = joined_leak_route::Replay {
        cfg: &cfg,
        context: &context,
        alias: &alias,
        joined: &joined,
        tie: tie.as_deref(),
        acquisition_lines: &acquisition_lines,
        entry: entry_custody,
    };
    let decided = joined_leak_route::candidates(&replay, &incoming, &diagnostics);
    // Card SETTLED-LEAK-MARK-WITHOUT-UNKNOWN-LEAF: census (feature-gated).
    mark_without_unknown_route::record(&replay, &incoming, &held_leaks, &diagnostics);
    // Card SETTLED-LEAK-MARK-LEAFLESS: a live marked identity beside no
    // blocking leaf, also left by rule 74c's held reports.
    let leafless = mark_leafless_route::candidates(&replay, &incoming, &diagnostics);
    // Card NULLABLE-GUARDED-RELEASE (rule 74c): publish every held leak the
    // settled exit does not withdraw and rule 84 does not decide.
    held_leaks.settle(
        &cfg,
        &incoming,
        &decided.union(&leafless).copied().collect(),
        &mut diagnostics,
    );
    // Rule 84: publish every decided leak a path avoiding every mark carries.
    joined_leak_route::settle(&replay, &incoming, &decided, &mut diagnostics);
    // Card SETTLED-LEAK-MARK-LEAFLESS: witnessed, a leak; otherwise the reason.
    mark_leafless_route::settle(&replay, &incoming, &leafless, &mut diagnostics);

    // Cycle 19 + FP-PLUG-INTERIOR-RETURN-AND-CONTAINER-ESCAPE downgrade
    // (fail-closed `Unsafe -> Unknown` only; verified in
    // `QCore.CustodyFpClassifier` and `QCore.InteriorReturnContainerFp`):
    // downgrade unvalidated leaks and release-after-escape accusations.
    let release_unknown_alias_lines: BTreeSet<usize> = incoming
        .iter()
        .flatten()
        .flat_map(|state| state.release_unknown_alias_lines.iter().copied())
        .collect();
    let transfer_unknown_alias_lines: BTreeSet<usize> = incoming
        .iter()
        .flatten()
        .flat_map(|state| state.transfer_unknown_alias_lines.iter().copied())
        .collect();
    const INDIRECT_ACCESS_REFUSAL: &str =
        "indirect memory access is outside the resource projection";
    let mut indirect_access_lines = BTreeSet::new();
    let mut indirect_poison_nodes: Vec<(usize, &super::RefusedWrites)> = Vec::new();
    for (id, node) in cfg.nodes.iter().enumerate() {
        if incoming[id].is_none() || node.line == 0 {
            continue;
        }
        if let LegacyInstruction::Unknown {
            description,
            writes,
        } = &node.instruction
            && description == INDIRECT_ACCESS_REFUSAL
        {
            indirect_access_lines.insert(node.line);
            indirect_poison_nodes.push((node.line, writes));
        }
    }
    let mut interior_return_poison_lines: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    if !indirect_poison_nodes.is_empty() {
        for (id, node) in cfg.nodes.iter().enumerate() {
            let Some(state) = incoming[id].as_ref() else {
                continue;
            };
            if !node.is_exit || node.line == 0 {
                continue;
            }
            let source = match &node.instruction {
                LegacyInstruction::EscapeIfOwned { source }
                | LegacyInstruction::Escape { source }
                    if source != return_call::NULL_RETURN_PLACE =>
                {
                    source.as_str()
                }
                _ => continue,
            };
            if context.traversal.is_custody_free_scalar(source)
                || state.guarded_null.contains(source)
            {
                continue;
            }
            if state.pointers.get(source).is_some_and(|ptr| !ptr.unknown) {
                continue;
            }
            for &(uline, writes) in &indirect_poison_nodes {
                if uline < node.line && writes.poisons(source) {
                    interior_return_poison_lines
                        .entry(node.line)
                        .or_default()
                        .insert(uline);
                }
            }
        }
    }
    // Rule 74q (user decision 2027-01-02): the reached stores through a place
    // no out-parameter contract sanctions, as `reject_unsanctioned_store` and
    // the owned-result refusal read them.
    let out_stores = cfg
        .nodes
        .iter()
        .enumerate()
        .filter(|(id, _)| incoming[*id].is_some())
        .filter_map(|(id, node)| {
            let place = match &node.instruction {
                LegacyInstruction::Alias { destination, .. }
                | LegacyInstruction::Clear { destination }
                | LegacyInstruction::InteriorMoveOut { destination, .. } => destination.as_str(),
                LegacyInstruction::ContractCall {
                    destination: Some(destination),
                    ..
                } => destination.as_str(),
                _ => return None,
            };
            (is_indirect_place(place) && !context.sanctioned.contains(place)).then_some((id, place))
        })
        .collect::<Vec<_>>();
    let overwritten_out_store_lines =
        crate::custody_fp_classifier::overwritten_out_store_lines(&cfg.nodes, &out_stores, |id| {
            incoming[id].is_some()
        });
    let fp_context = crate::custody_fp_classifier::FpDowngradeContext {
        overwritten_out_store_lines,
        transfer_unknown_alias_lines,
        indirect_access_lines,
        interior_return_poison_lines,
    };
    let _ = crate::custody_fp_classifier::downgrade_unvalidated_unsafe_with_context(
        &mut diagnostics,
        crate::custody_fp_classifier::ZeroLine::of(&cfg.nodes, |id| incoming[id].is_some()),
        &release_unknown_alias_lines,
        &fp_context,
    );

    if incoming.iter().flatten().any(|state| state.widened) {
        diagnostics.insert(LegacyDiagnostic {
            function: cfg.function.clone(),
            line: 0,
            kind: LegacyDiagnosticKind::Unsupported {
                description: format!(
                    "alias set exceeded {MAX_ALIAS_TARGETS} targets and was widened"
                ),
            },
        });
    }

    // ALIAS-LOCALS-BORROW-LIVENESS: the `Borrowed` liveness precondition, read
    // from the settled incoming states for the same reason the exit pass below
    // is: it is a *must* fact, and a must fact read on an intermediate iterate
    // would depend on the work-list schedule. Read-only — see
    // [`crate::borrow_liveness`].
    require_live_borrowed_actuals(
        &cfg,
        &incoming,
        &context.collection_owners(),
        &mut diagnostics,
    );
    // Card MAY-ALIAS-VOID-RELEASE: a released plain local `void *` without
    // fresh local provenance is treated as an unread record, read from the
    // same settled incoming states so it never perturbs the custody work list.
    super::source_record_reads::require_void_releases(
        &cfg,
        &incoming,
        &context.not_new,
        &alias,
        &mut diagnostics,
    );
    // Card FORGET-MARK-BORROWED-USE (rule 43): a borrowed use of an identity
    // a clause's forget withdrew, from the same settled states. Read-only.
    forget_marked_use_route::refuse_uses(
        &cfg,
        &incoming,
        &context.collection_owners(),
        &mut diagnostics,
    );
    report_retained_loop_exit_edges(&cfg, &incoming, &context.site_kinds, &mut diagnostics);
    report_retained_loop_body_edges(&cfg, &incoming, &context.site_kinds, &mut diagnostics);
    // Card CG04-LOOP-SITE-GENERATIONS: the re-acquisitions an earlier
    // generation reaches, from the settled states (parity only).
    loop_generations_route::record_exposure(&cfg, &incoming);
    // Card CG10-BOUND-UNTRACKED-ROOTS: every chain root the never-bound
    // premise does not cover, from the settled states (parity only).
    bound_untracked_route::record_census(&cfg, &incoming);
    // Card CG10-BOUND-ROOT-NULLABLE-OR-TRACKED (rule 77a): parity only.
    untracked_null_test_route::record_census(&cfg, &incoming);
    // Card W43-DESCRIPTOR-RESOURCE-TRACKING: the kind-mismatched release and the
    // use-after-close candidates, from the same settled states.
    report_kind_violations(
        &cfg,
        &incoming,
        &acquisition_lines,
        &context.site_kinds,
        &mut diagnostics,
    );
    // Card CG25-THREAD-KEY-AUTOMATIC-REVISIT (rule 11v (7)): a by-value use of
    // a tracked key that its creation status has not certified, from the same
    // settled states.
    in_place_custody::report_uncertified_key_uses(&cfg, &incoming, &mut diagnostics);
    // Card W43-LIBC-RESULT-ALIAS: the two derived-pointer violation candidates,
    // read from the same settled states for the same reason — a binding's
    // derivation can still widen to `Mixed` on a later iterate.
    report_derived_pointer_violations(
        &cfg,
        &incoming,
        &acquisition_lines,
        &context.collection_owners(),
        &mut diagnostics,
    );
    // Card W43-INDIRECT-ACCESS-GENERAL: a typed scalar access through a base
    // released on some reaching path, from the same settled states.
    report_indirect_scalar_violations(&cfg, &incoming, &acquisition_lines, &mut diagnostics);
    // Card W43-INDEXED-RESOURCE-COLLECTIONS: element double releases,
    // element uses after release, overwritten live elements and element
    // operations through a released array, from the same settled states.
    report_collection_violations(
        &cfg,
        &incoming,
        &acquisition_lines,
        &context.collection_owners(),
        &mut diagnostics,
    );
    // Card W43-COLLECTION-UNREACHED-ELEMENT-NODE: an element node carrying a
    // fallback refusal that no abstract state reaches cannot bypass the
    // certificate firewall's retained-`Unknown` check.
    report_unreached_element_nodes(&cfg, &incoming, &mut diagnostics);
    // Card W44-LEAK-PIN-AUDIT: the leak-witness census (a measurement only).
    #[cfg(feature = "indirect-census")]
    leak_witness::record(&replay, &incoming, &diagnostics);

    // Read the settled exit states once the work list is stable, so that a
    // summary describes the joined behavior of every reachable return rather
    // than an intermediate iterate. Diagnostics are already recorded above;
    // this pass only observes.
    let mut observations = Vec::new();
    let mut exits = Vec::new();
    let mut lifetime_effects = BTreeSet::new();
    let mut withheld = Vec::new();
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        if !node.is_exit {
            continue;
        }
        let Some(state) = incoming[node_id].clone() else {
            continue;
        };
        let mut ignored = BTreeSet::new();
        // Card CG04-LOOP-SITE-GENERATIONS: as in the work list.
        let (state, shifted) = loop_generations_route::shift(
            &cfg.function,
            &cfg.pass_guarded_sites,
            node,
            state,
            &mut ignored,
        );
        let conditional_release = joined_provenance::release_site(node, &state, &joined[node_id]);
        // Card W44-LEAK-PIN-AUDIT: the refused hand-on rule, as in the work list.
        let handed = refused_operands::read_sites(&state, &cfg.publications.line_reads, node);
        let handed_interior =
            refused_operands::read_interior(&state, &cfg.publications.line_reads, node);
        let watched = super::owned_unless::watch(&state);
        let before_flags = BeforeScalarFlags::capture(&state);
        let mut output = transfer(
            &cfg.function,
            node_id,
            node,
            state,
            &acquisition_lines,
            &context,
            &alias[node_id],
            &mut ignored,
        );
        update_nonzero_scalar_flags(
            node_id,
            node,
            &cfg.nonzero_scalar_writes,
            &before_flags,
            &mut output,
        );
        super::owned_unless::after_node(
            &cfg.function,
            node.line,
            watched,
            &mut output,
            &mut ignored,
        );
        joined_provenance::finish_release(conditional_release, &mut output, &ignored);
        refused_operands::apply(&mut output, &handed, &ignored);
        refused_operands::apply_interior(&mut output, &handed_interior, &ignored);
        loop_generations_route::settle_refused(&shifted, &mut output, &ignored);
        output.unmodeled |= ignored.iter().any(is_path_poisoning);
        // Card W43-INDEXED-RESOURCE-COLLECTIONS: an element obligation left at
        // this settled exit.
        report_collection_exit(
            &cfg.function,
            node.line,
            &output,
            &entry_custody.exempt_sites(&output),
            &acquisition_lines,
            &mut diagnostics,
        );
        for record in &output.retained {
            if let Some(proof) = output.forwarded_lifetimes.get(record) {
                let mut proof = proof.clone();
                proof.registration.poisoned |= output.poisoned.contains(record);
                lifetime_effects.insert(proof);
            }
        }
        observations.push(observe_exit(
            node,
            &output,
            entry_custody,
            &context.traversal,
            &context.site_kinds,
        ));
        exits.push(observe_residual(
            node_id,
            node,
            &output,
            &acquisition_lines,
            entry_custody,
        ));
        withheld.push((
            node.line,
            loop_generations_route::withheld(&output, &entry_custody.exempt_sites(&output)),
        ));
        // Card B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED: the floor under every
        // rule, from the settled exit state.
        field_link_join_route::exit_backstop(
            &cfg.function,
            node.line,
            &output,
            &entry_custody.exempt_sites(&output),
            &mut diagnostics,
        );
    }

    // Card R130-CFL-ARENA-EXT (rule 111 (3)): no accusation rests on an
    // undecided arm, read from the settled states.
    super::owned_unless::settle_diagnostics(&incoming, &acquisition_lines, &mut diagnostics);
    // Card CB-5 (rule 5h): no leak rests on two uncorrelated scalar
    // observations that only a hidden write can make disagree.
    super::observation_leak::settle_diagnostics(&cfg, &acquisition_lines, &mut diagnostics);
    // Card FP-PLUG-UNESTABLISHED-NORETURN-DOWNGRADE (C-19): downgrade
    // `DoubleRelease` / `UseAfterRelease` / `ReleaseAfterEscape` after an
    // unestablished no-return call (`Unsafe -> Unknown` only; verified in
    // `QCore.UnestablishedNoreturnFp`). Run after settled-state violation
    // passes so their diagnostics are covered too.
    let _ = crate::custody_fp_classifier::downgrade_unestablished_noreturn(&mut diagnostics);
    let diagnostics = diagnostics.into_iter().collect::<Vec<_>>();
    let status = classify_diagnostics(&diagnostics);
    // Card CG04-LOOP-SITE-GENERATIONS: the census of Safe results resting on
    // a possibly-live identity whose effect is unresolved (parity only).
    loop_generations_route::record_withheld(&cfg.function, status, &withheld, &acquisition_lines);
    let mut rule_obligations = crate::arm_obligations::Carried::default();
    if context.out_slot_borrow_frame_used.get() {
        rule_obligations
            .premises
            .insert(crate::arm_obligations::Carriage {
                rule: out_slot_call_write::global_reach::RULE.to_owned(),
                name: out_slot_call_write::global_reach::PREMISE.to_owned(),
            });
    }
    if context.owned_members_used.get() {
        // The rows that read this body's summary list the premise too.
        crate::arm_obligations::carry_declaration_premise(
            &cfg.function,
            super::owned_members::RULE,
            super::owned_members::PREMISE,
        );
        rule_obligations
            .premises
            .insert(crate::arm_obligations::Carriage {
                rule: super::owned_members::RULE.to_owned(),
                name: super::owned_members::PREMISE.to_owned(),
            });
    }
    (
        LegacyFunctionSummary {
            function: cfg.function.clone(),
            status,
            diagnostics,
            fixed_point_steps: steps,
            cfg,
            exits,
            counted_users: Vec::new(),
            refutations: Vec::new(),
            null_premises: Vec::new(),
            lifetime_effects,
            rule_obligations,
            applied_contracts: context.applied_contracts.into_inner(),
        },
        observations,
    )
}

/// Whether a diagnostic means the path that produced it can support no custody
/// claim. `Leak` is deliberately absent: it is reported *at* an exit by
/// [`report_leaks`], and it is exactly the residual this ledger describes
/// rather than a reason to refuse describing it.
pub(super) fn is_path_poisoning(diagnostic: &LegacyDiagnostic) -> bool {
    matches!(
        diagnostic.kind,
        LegacyDiagnosticKind::Unsupported { .. }
            | LegacyDiagnosticKind::UnknownAlias { .. }
            | LegacyDiagnosticKind::SummaryConflict { .. }
            | LegacyDiagnosticKind::DoubleRelease { .. }
            | LegacyDiagnosticKind::ReleaseAfterEscape { .. }
            | LegacyDiagnosticKind::CustodyConflict { .. }
            | LegacyDiagnosticKind::InvalidRelease { .. }
            | LegacyDiagnosticKind::UseAfterRelease { .. }
            | LegacyDiagnosticKind::KindMismatchedRelease { .. }
            | LegacyDiagnosticKind::UseAfterClose { .. }
    )
}

/// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: one edge's refinement. `false`
/// when the edge is infeasible.
pub(super) fn refine_collection_edge(
    node: &LegacyCfgNode,
    edge: usize,
    state: &mut AbstractState,
    owners: &CollectionOwners<'_>,
) -> bool {
    match &node.instruction {
        LegacyInstruction::BranchOnElementNull {
            base,
            index,
            true_is_null,
            ..
        } => {
            let Some(owner) = owners.owner(state, base) else {
                return true;
            };
            let assume_null = if edge == 0 {
                *true_is_null
            } else {
                !*true_is_null
            };
            let mut feasible = true;
            with_collection(state, &owner, |ranges, facts| {
                if ranges.test_null(&index.term(), assume_null, facts)
                    == crate::indexed_collection::TestOutcome::Infeasible
                {
                    feasible = false;
                }
                true
            });
            feasible
        }
        LegacyInstruction::CountedLoopHeader {
            index,
            bound,
            require_entry_zero,
        } => {
            if *require_entry_zero && !state.counted_entry_zero.contains(index) {
                if edge != 0 {
                    state.index_bounds.remove(index);
                    let owners = state.collections.keys().cloned().collect::<Vec<_>>();
                    for owner in owners {
                        if state
                            .collections
                            .get(&owner)
                            .is_some_and(|c| c.mentions(index))
                        {
                            state
                                .collections
                                .insert(owner, crate::indexed_collection::Collection::Unknown);
                        }
                    }
                }
                return true;
            }
            if edge == 0 {
                // The index is never negative, so a bound that is zero when
                // clamped admits no iteration: the body edge's collection
                // facts are vacuous.
                if crate::indexed_collection::le(
                    bound,
                    &crate::indexed_collection::Term::Const(0),
                    state,
                ) {
                    state.collection_vacuous = true;
                }
                state
                    .index_bounds
                    .entry(index.clone())
                    .or_default()
                    .insert(bound.clone());
            } else {
                state.index_bounds.remove(index);
                state.counted_entry_zero.remove(index);
                // `index = max(0, bound)` here: an index still zero means the
                // loop ran no iteration, so the bound is zero when clamped.
                if crate::indexed_collection::Scalars::is_zero(state, index)
                    && let Some(name) = bound.name()
                {
                    state.clamped_zero.insert(name.to_owned());
                }
                state.index_eq.insert(index.clone(), bound.clone());
                let owners = state.collections.keys().cloned().collect::<Vec<_>>();
                for owner in owners {
                    if let Some(crate::indexed_collection::Collection::Known(mut ranges)) =
                        state.collections.get(&owner).cloned()
                    {
                        let collection = if ranges.substitute(index, bound, state) {
                            crate::indexed_collection::Collection::Known(ranges)
                        } else {
                            crate::indexed_collection::Collection::Unknown
                        };
                        state.collections.insert(owner, collection);
                    }
                }
            }
            true
        }
        LegacyInstruction::DecrementLoopHeader { index, .. } => {
            if edge == 0 {
                if crate::indexed_collection::le(
                    &crate::indexed_collection::Term::var(index),
                    &crate::indexed_collection::Term::Const(0),
                    state,
                ) {
                    state.collection_vacuous = true;
                } else {
                    let first_iter_upper = state.index_eq.get(index).cloned();
                    step_dec_collections(state, index, first_iter_upper.as_ref());
                    state.pointers.remove(index);
                }
            } else {
                // On the exit edge `index <= 0`: if `index == bound` still
                // holds (zero iterations ran), then `bound` is zero when
                // clamped, matching `CountedLoopHeader`'s exit-edge rule.
                if let Some(bound) = state.index_eq.get(index)
                    && let Some(name) = bound.name()
                {
                    state.clamped_zero.insert(name.to_owned());
                }
                let owners = state.collections.keys().cloned().collect::<Vec<_>>();
                for owner in owners {
                    if let Some(crate::indexed_collection::Collection::Known(mut ranges)) =
                        state.collections.get(&owner).cloned()
                        && ranges.mentions(index)
                    {
                        let collection = if ranges.substitute(
                            index,
                            &crate::indexed_collection::Term::Const(0),
                            state,
                        ) {
                            crate::indexed_collection::Collection::Known(ranges)
                        } else {
                            crate::indexed_collection::Collection::Unknown
                        };
                        state.collections.insert(owner, collection);
                    }
                }
                state.index_bounds.remove(index);
                state.clamped_zero.remove(index);
                state.index_zero.remove(index);
                state.counted_entry_zero.remove(index);
                state.index_eq.remove(index);
                state
                    .index_eq
                    .retain(|_, v| v.name() != Some(index.as_str()));
                for bounds in state.index_bounds.values_mut() {
                    bounds.retain(|bound| bound.name() != Some(index.as_str()));
                }
                state.pointers.remove(index);
            }
            true
        }
        _ => true,
    }
}

/// The acquisition line of the lowest site in `sites`, for a diagnostic.
pub(super) fn element_line(
    acquisition_lines: &BTreeMap<usize, usize>,
    sites: &BTreeSet<usize>,
) -> usize {
    sites
        .first()
        .map_or(0, |site| acquisition_line(acquisition_lines, *site))
}

/// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: the element violation
/// candidates, read from the **settled** incoming states (constraint 6). The
/// transfer function has already refused or poisoned each of these paths; this
/// only reports. Every candidate is provisional `Unsafe` under the existing
/// policy and never a validated upstream defect.
///
/// * an element operation through an array settled on one identity released
///   on a reaching path — `use_after_release` (the array's own acquisition);
/// * releasing an element provably released already — `double_release`;
/// * testing an element provably released — `use_after_release`;
/// * storing over an element provably holding a live, non-null resource —
///   `leak` of that resource.
pub(super) fn report_collection_violations(
    cfg: &LegacyCfg,
    incoming: &[Option<AbstractState>],
    acquisition_lines: &BTreeMap<usize, usize>,
    owners: &CollectionOwners<'_>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        let Some(state) = incoming[node_id]
            .as_ref()
            .filter(|state| !state.collection_vacuous)
        else {
            continue;
        };
        let (base, index) = match &node.instruction {
            LegacyInstruction::ElementStore { base, index, .. }
            | LegacyInstruction::ElementRelease { base, index, .. }
            | LegacyInstruction::BranchOnElementNull { base, index, .. } => (base, index),
            _ => continue,
        };
        let mut report = |kind| {
            diagnostics.insert(LegacyDiagnostic {
                function: cfg.function.clone(),
                line: node.line,
                kind,
            });
        };
        if let Some(pointer) = state.pointers.get(base)
            && !pointer.unknown
            && pointer.targets.len() == 1
            && let Some(site) = pointer.targets.first().copied()
            && !state.unresolved_effect_sites.contains(&site)
            && state
                .resources
                .get(&site)
                .is_some_and(|status| status & RELEASED != 0)
        {
            report(LegacyDiagnosticKind::UseAfterRelease {
                acquisition_line: acquisition_line(acquisition_lines, site),
            });
            continue;
        }
        let Some(owner) = owners.owner(state, base) else {
            continue;
        };
        let crate::indexed_collection::Collection::Known(mut ranges) =
            state.collections.get(&owner).cloned().unwrap_or_default()
        else {
            continue;
        };
        match &node.instruction {
            LegacyInstruction::ElementRelease { kind, .. } => {
                match ranges.release(&index.term(), *kind, state) {
                    crate::indexed_collection::ReleaseOutcome::Again(sites) => {
                        report(LegacyDiagnosticKind::DoubleRelease {
                            acquisition_line: element_line(acquisition_lines, &sites),
                        });
                    }
                    crate::indexed_collection::ReleaseOutcome::KindMismatch {
                        acquired,
                        released,
                        sites,
                    } => {
                        report(LegacyDiagnosticKind::KindMismatchedRelease {
                            acquisition_line: element_line(acquisition_lines, &sites),
                            acquired,
                            released,
                        });
                    }
                    _ => {}
                }
            }
            LegacyInstruction::BranchOnElementNull { .. } => {
                if let crate::indexed_collection::TestOutcome::Released(sites) =
                    ranges.test_null(&index.term(), true, state)
                {
                    report(LegacyDiagnosticKind::UseAfterRelease {
                        acquisition_line: element_line(acquisition_lines, &sites),
                    });
                }
            }
            LegacyInstruction::ElementStore { .. } => {
                let slot = crate::indexed_collection::Slot::Null;
                if let crate::indexed_collection::StoreOutcome::Overwrote(sites) =
                    ranges.store(&index.term(), slot, state)
                {
                    report(LegacyDiagnosticKind::Leak {
                        acquisition_line: element_line(acquisition_lines, &sites),
                    });
                }
            }
            _ => {}
        }
    }
}

/// Card **W43-COLLECTION-UNREACHED-ELEMENT-NODE**: an element node
/// (`ElementStore`, `ElementRelease`, `BranchOnElementNull`) wraps the
/// classifier's `LegacyInstruction::Unknown` refusal as `fallback`. When the
/// abstract semantics reaches the node (`incoming[node_id].is_some()`), it
/// either resolves the collection or applies `fallback`; when no state reaches
/// the node (`incoming[node_id].is_none()`), `transfer` never runs and the
/// certificate firewall's `LegacyInstruction::Unknown` scan would not see the
/// wrapped refusal. Emit the fallback's `Unsupported` refusal fail-closed from
/// the settled states so an unreached element node on a pruned or dead path
/// cannot bypass the firewall while every reachable resolved element node stays
/// untouched. Mirrors `QCore.CollectionUnreachedElementNode`.
fn report_unreached_element_nodes(
    cfg: &LegacyCfg,
    incoming: &[Option<AbstractState>],
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        if incoming[node_id].is_some() {
            continue;
        }
        let fallback = match &node.instruction {
            LegacyInstruction::ElementStore { fallback, .. }
            | LegacyInstruction::ElementRelease { fallback, .. }
            | LegacyInstruction::BranchOnElementNull { fallback, .. } => fallback.as_ref(),
            _ => continue,
        };
        if let LegacyInstruction::Unknown { description, .. } = fallback {
            diagnostics.insert(LegacyDiagnostic {
                function: cfg.function.clone(),
                line: node.line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: description.clone(),
                },
            });
        }
    }
}

/// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: what one settled exit leaves in
/// its collections. An array released, still held, or refuted at this exit
/// while a live segment remains leaks those elements — no name but the array
/// holds them (a `leak` candidate at the exit, named by an element's
/// acquisition). An array that escaped carries its elements with it, as a
/// member link's children escape with their aggregate. A collection whose
/// ranges are `Unknown`, or whose array escaped on some paths only, supports
/// no claim: the exit is refused unless its path is already refused.
pub(super) fn report_collection_exit(
    function: &str,
    line: usize,
    state: &AbstractState,
    // Sites the caller receives through a declared out slot: an array handed
    // back that way carries its elements with it, exactly as a returned one.
    exempt: &BTreeSet<usize>,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    if state.collection_vacuous {
        return;
    }
    for (owner, collection) in &state.collections {
        let (status, escaped, unresolved) = match owner {
            crate::indexed_collection::CollectionOwner::HeapSite(site) => {
                let status = state.resources.get(site).copied().unwrap_or(0);
                let status = if exempt.contains(site) && status == LIVE {
                    ESCAPED
                } else {
                    status
                };
                (
                    status,
                    status & ESCAPED != 0,
                    state.unresolved_effect_sites.contains(site),
                )
            }
            // Card W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS: an
            // automatic array has frame lifetime and can never escape.
            crate::indexed_collection::CollectionOwner::AutomaticArray(_) => (0, false, false),
        };
        let undecided = match collection {
            crate::indexed_collection::Collection::Unknown => true,
            crate::indexed_collection::Collection::Known(ranges) => {
                match ranges.live_sites(state) {
                    None => false,
                    Some(_) if escaped && status == ESCAPED => false,
                    Some(_) if escaped || unresolved => true,
                    Some(sites) => {
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::Leak {
                                acquisition_line: element_line(acquisition_lines, &sites),
                            },
                        });
                        false
                    }
                }
            }
        };
        if undecided && !state.unmodeled {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: COLLECTION_UNDECIDED.to_owned(),
                },
            });
        }
    }
}

/// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: the refusal an exit reports when
/// a collection's element obligations could not be settled on its path.
pub(crate) const COLLECTION_UNDECIDED: &str =
    "indexed collection element ranges are not established at this exit";

/// Whether any collection at this state keeps a custody claim from being made:
/// an `Unknown` one, or one that may still owe under an array that did not
/// escape exactly.
pub(super) fn collection_blocks_claim(state: &AbstractState) -> bool {
    !state.collection_vacuous
        && state.collections.iter().any(|(owner, collection)| {
            matches!(collection, crate::indexed_collection::Collection::Unknown)
                || (collection.may_owe(state)
                    && match owner {
                        crate::indexed_collection::CollectionOwner::HeapSite(site) => {
                            state.resources.get(site) != Some(&ESCAPED)
                        }
                        crate::indexed_collection::CollectionOwner::AutomaticArray(_) => true,
                    })
        })
}

/// Whether `site` carries a collection that may still owe, or whose ranges are
/// unknown: its exit value is then not the plain identity a summary names.
pub(super) fn carries_collection(state: &AbstractState, site: usize) -> bool {
    !state.collection_vacuous
        && state
            .collections
            .get(&crate::indexed_collection::CollectionOwner::HeapSite(site))
            .is_some_and(|collection| collection.may_owe(state))
}

/// Read one exit's custody residual out of its settled state.
pub(super) fn observe_residual(
    node_id: LegacyNodeId,
    node: &LegacyCfgNode,
    state: &AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    entry: &EntryCustody,
) -> LegacyExitResidual {
    let exempt = entry.exempt_sites(state);
    let sites = state
        .resources
        .keys()
        .copied()
        .filter(|site| !exempt.contains(site))
        .map(|site| LegacyResidualSite {
            site,
            acquisition_line: acquisition_line(acquisition_lines, site),
            disposition: site_disposition(state, site),
        })
        .collect::<Vec<_>>();
    let indeterminate = state.unmodeled
        || state.widened
        // Card W43-INDEXED-RESOURCE-COLLECTIONS: element obligations this
        // record's per-site dispositions cannot name.
        || collection_blocks_claim(state)
        || sites
            .iter()
            .any(|site| site.disposition == SiteDisposition::Mixed);
    let custody = if indeterminate {
        ExitCustody::Unknown
    } else if sites
        .iter()
        .any(|site| site.disposition == SiteDisposition::Live)
    {
        ExitCustody::Residual
    } else {
        ExitCustody::Discharged
    };
    LegacyExitResidual {
        node: node_id,
        line: node.line,
        custody,
        sites,
    }
}

/// Card **CTWIN-PUBLISH**: report a store of a tracked identity into an object
/// that outlives the call, and poison the path exactly as any other unmodeled
/// construct does.
///
/// **Why refusal rather than an escape.** Modeling the store as an
/// [`LegacyInstruction::Escape`] would be fail-closed in one direction only.
/// A published-then-released body would become a `ReleaseAfterEscape`, but a
/// published-and-*not*-released body — measured `Unsafe` with a `Leak` before
/// this card — would become **`Safe`**, because the escape discharges the
/// residual. That is a promotion, and it asserts an accounting no contract
/// states: unlike a return or a declared consuming position, a store into a
/// file-scope object hands custody to no named party. Both directions are
/// therefore withdrawn: this projection can say nothing about a resource whose
/// custody left through an unmodeled publication protocol.
pub(super) fn reject_publication(
    function: &str,
    line: usize,
    place: &str,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::Unsupported {
            description: format!(
                "publication of a tracked resource into the static-storage object `{place}` is outside the resource projection"
            ),
        },
    });
    for pointer in state.pointers.values_mut() {
        pointer.unknown = true;
        pointer.may_be_null = true;
    }
}

/// Report an indirect store the contract in force does not sanction, and
/// poison the state exactly as an unmodeled construct would. The importer
/// *names* `*out` so an out-parameter contract can describe it; without such a
/// contract the store is as opaque as it was before out slots existed.
pub(super) fn reject_unsanctioned_store(
    function: &str,
    line: usize,
    place: &str,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::Unsupported {
            description: format!("store through `{place}` without an out-parameter contract"),
        },
    });
    for pointer in state.pointers.values_mut() {
        pointer.unknown = true;
        pointer.may_be_null = true;
    }
}

/// The transfer function: the pre-card transfer, plus card
/// **W43-INDEXED-RESOURCE-COLLECTIONS**'s element operations and the three
/// effects every other instruction has on collections. In a function with no
/// element operation the state carries no collection, and this is exactly
/// [`transfer_base`].
/// Card **CG25-RESOURCE-KINDS** (rule 11v): every transfer, then the status
/// witnesses: a name the instruction writes witnesses nothing any more, and an
/// in-place initialiser's status destination starts witnessing its site.
/// What an [`LegacyInstruction::OffsetReturn`] is on a path reaching it in
/// `state`: the `return` position's refusal where some base binds a live
/// tracked identity (the offset escapes it unmodeled), else the `NoOp` the
/// admitted expression always was.
fn offset_return_instruction(
    state: &AbstractState,
    bases: &[String],
    writes: &RefusedWrites,
) -> LegacyInstruction {
    let escapes_tracked = bases.iter().any(|base| {
        state.pointers.get(base).is_some_and(|pointer| {
            pointer.targets.iter().any(|site| {
                state
                    .resources
                    .get(site)
                    .is_some_and(|&status| status & LIVE != 0)
            })
        })
    });
    if escapes_tracked {
        LegacyInstruction::Unknown {
            description: super::RETURN_EXPRESSION_REFUSAL.to_owned(),
            writes: writes.clone(),
        }
    } else {
        LegacyInstruction::NoOp
    }
}

/// `node` with its [`LegacyInstruction::OffsetReturn`] decided on this
/// path ([`offset_return_instruction`]); `None` for every other node. Each
/// transfer entry point reads the decided node, so no rule below it ever
/// meets the undecided variant.
pub(super) fn decide_offset_return(
    node: &LegacyCfgNode,
    state: &AbstractState,
) -> Option<LegacyCfgNode> {
    match &node.instruction {
        LegacyInstruction::OffsetReturn { bases, writes } => Some(LegacyCfgNode {
            instruction: offset_return_instruction(state, bases, writes),
            ..node.clone()
        }),
        LegacyInstruction::CallbackFormalCall {
            formal,
            destination,
            argument_names,
            writes,
            ..
        } => {
            let instruction = match super::called_function_pointer_formal::decide_at_transfer(
                formal,
                destination.as_deref(),
                argument_names,
                &state.guarded_nonnull,
                &state.pointers,
            ) {
                Ok(Some(dest)) => LegacyInstruction::ForgetScalar { destination: dest },
                Ok(None) => LegacyInstruction::NoOp,
                Err(description) => LegacyInstruction::Unknown {
                    description,
                    writes: writes.clone(),
                },
            };
            Some(LegacyCfgNode {
                instruction,
                ..node.clone()
            })
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn transfer(
    function: &str,
    node_id: usize,
    node: &LegacyCfgNode,
    state: AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    context: &TransferContext<'_>,
    alias: &NodeAliasFacts,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> AbstractState {
    // An offset `return` is decided against this path's bindings and is then
    // exactly one of the two instructions it stands for.
    let decided = decide_offset_return(node, &state);
    let node = decided.as_ref().unwrap_or(node);
    // Card MAY-ALIAS-RELEASED-PLACE: asked before any route, because one that
    // answers for the node itself (a sub-object store, a move out) never
    // reaches `transfer_base`. A released name poisons the state and sends
    // those routes there; a released place does not.
    super::source_record_reads::require(
        function,
        node,
        &state,
        &context.not_new,
        alias,
        &context.owned_members_used,
        diagnostics,
    );
    // Card SLOT-MOVE-AND-INTERIOR-BORROW (rules 12x, 12y): reads of
    // invalidated names refuse, and mutations end the borrows they may reach.
    let lookup_result = context
        .lookup_tracking
        .then(|| lookup_route::resolve(node, &state, &context.site_kinds))
        .flatten();
    let lookup_store = context
        .lookup_tracking
        .then(|| {
            lookup_route::stored_link(
                node,
                &state,
                &context.caller_sites,
                &context.lookup_pointer_records,
            )
        })
        .flatten();
    let mut state = state;
    if context.lookup_tracking {
        lookup_route::prepare_removed(node, &mut state);
    }
    let state = slot_move_route::before(
        function,
        node,
        state,
        &context.traversal.scalars,
        diagnostics,
    );
    // Card LERI-HELD-AND-LINK-MEMBER-PREMISES (gateway rule 46): a nested
    // call runs before the call it is nested in and may write any memory it
    // is handed, so no link record of an object it may reach survives into
    // the call (card LINK-RECORD-KILL-POLICY-SCALAR-CALLS: only those).
    let mut state = state;
    // Card SLOT-POINTEE-RESULT-STORED-BACK (rule 12x amended): `L = R` over a
    // non-null slot pointee borrow of `L` itself is transferred as a no-op.
    let stored_back = (lookup_result.is_none() && lookup_store.is_none())
        .then(|| super::slot_pointee_stored_back_route::rewrite(node, &mut state))
        .flatten();
    let node = stored_back.as_ref().unwrap_or(node);
    container_publication::link_member::before_nested(&node.instruction, &mut state);
    // UNTRACKED-BASE-NULL-JOIN-DISCHARGE hook (rule 83) + NULL-JOIN-CORRELATED-GUARD
    // + K5-LOOP-CARRIED-LOADED-DEREFERENCE.
    let null_on_path = state.null_on_path.clone();
    let null_correlated = state.null_correlated.clone();
    let before_active_value_guards = state.active_value_guards.clone();
    let before_negated_value_guards = state.negated_value_guards.clone();
    let before_value_guard_correlated = state.value_guard_correlated.clone();
    let before_guard_cleared_null = state.guard_cleared_null.clone();
    // Binding-status correlation snapshots before transfer.
    let before_pointers = state.pointers.clone();
    let before_resources = state.resources.clone();
    let before_released_bindings = state.released_bindings.clone();
    let before_escaped_bindings = state.escaped_bindings.clone();
    let before_arena_borrowed = state.arena_borrowed.clone();
    let before_multi_parent_borrows = state.multi_parent_borrows.clone();
    let before_pending_ptr_handoffs = state.pending_ptr_handoffs.clone();
    let before_pending_callback_return_outs = state.pending_callback_return_outs.clone();
    let before_pending_conditional_releases = state.pending_conditional_releases.clone();
    let mut output = transfer_dispatch(
        function,
        node_id,
        node,
        state,
        acquisition_lines,
        context,
        alias,
        diagnostics,
    );
    let is_arena_or_owned_call = matches!(
        &node.instruction,
        LegacyInstruction::ContractCall {
            contract,
            ..
        } if matches!(contract.result, ResourceReturnMode::ArenaOrOwned { .. })
            || contract.struct_field_arena_return.is_some()
    );
    let is_multi_parent_borrow_call = matches!(
        &node.instruction,
        LegacyInstruction::ContractCall {
            contract,
            ..
        } if contract.multi_parent_borrow.is_some()
    );
    let is_ptr_handoff_call = matches!(
        &node.instruction,
        LegacyInstruction::ContractCall {
            contract,
            ..
        } if !contract.ptr_nullness_handoffs.is_empty()
    );
    let is_callback_return_out_call = matches!(
        &node.instruction,
        LegacyInstruction::ContractCall {
            contract,
            ..
        } if !contract.callback_return_outs.is_empty()
    );
    let is_conditional_release_call = matches!(
        &node.instruction,
        LegacyInstruction::ContractCall {
            contract,
            ..
        } if !contract.conditional_releases.is_empty()
    );
    for name in rebound_names(&node.instruction) {
        output.guarded_nonnull.remove(name);
        output.guarded_null.remove(name);
        if !output.guarded_nonnull.is_empty() || !output.guarded_null.is_empty() {
            let arrow_prefix = format!("{name}->");
            let dot_prefix = format!("{name}.");
            output
                .guarded_nonnull
                .retain(|k| !k.starts_with(&arrow_prefix) && !k.starts_with(&dot_prefix));
            output
                .guarded_null
                .retain(|k| !k.starts_with(&arrow_prefix) && !k.starts_with(&dot_prefix));
        }
        if !is_arena_or_owned_call {
            if let LegacyInstruction::Alias {
                destination,
                source,
            } = &node.instruction
                && name == destination
            {
                if let Some(&acq_line) = before_arena_borrowed.get(source) {
                    output.arena_borrowed.insert(destination.clone(), acq_line);
                } else {
                    output.arena_borrowed.remove(destination);
                }
            } else {
                output.arena_borrowed.remove(name);
            }
        }
        if !is_multi_parent_borrow_call {
            if let LegacyInstruction::Alias {
                destination,
                source,
            } = &node.instruction
                && name == destination
            {
                if let Some(binding) = before_multi_parent_borrows.get(source) {
                    output
                        .multi_parent_borrows
                        .insert(destination.clone(), binding.clone());
                } else {
                    output.multi_parent_borrows.remove(destination);
                }
            } else {
                output.multi_parent_borrows.remove(name);
            }
        }
        if !before_pending_ptr_handoffs.is_empty() && !is_ptr_handoff_call {
            let mut updated = BTreeSet::new();
            for mut handoff in std::mem::take(&mut output.pending_ptr_handoffs) {
                if handoff.result_var == name {
                    handoff.result_var.clear();
                }
                updated.insert(handoff);
            }
            if let LegacyInstruction::Alias {
                destination,
                source,
            } = &node.instruction
                && name == destination
            {
                for handoff in &before_pending_ptr_handoffs {
                    if handoff.result_var == *source && !source.is_empty() {
                        let mut aliased = handoff.clone();
                        aliased.result_var = destination.clone();
                        updated.insert(aliased);
                    }
                }
            }
            output.pending_ptr_handoffs = updated;
        }
        if !before_pending_callback_return_outs.is_empty() && !is_callback_return_out_call {
            let mut updated = BTreeSet::new();
            for mut pending in std::mem::take(&mut output.pending_callback_return_outs) {
                if pending.result_var == name {
                    pending.result_var.clear();
                }
                updated.insert(pending);
            }
            if let LegacyInstruction::Alias {
                destination,
                source,
            } = &node.instruction
                && name == destination
            {
                for pending in &before_pending_callback_return_outs {
                    if pending.result_var == *source && !source.is_empty() {
                        let mut aliased = pending.clone();
                        aliased.result_var = destination.clone();
                        updated.insert(aliased);
                    }
                }
            }
            output.pending_callback_return_outs = updated;
        }
        if !before_pending_conditional_releases.is_empty() && !is_conditional_release_call {
            let mut updated = BTreeSet::new();
            for mut pending in std::mem::take(&mut output.pending_conditional_releases) {
                if pending.result_var == name {
                    pending.result_var.clear();
                }
                updated.insert(pending);
            }
            if let LegacyInstruction::Alias {
                destination,
                source,
            } = &node.instruction
                && name == destination
            {
                for pending in &before_pending_conditional_releases {
                    if pending.result_var == *source && !source.is_empty() {
                        let mut aliased = pending.clone();
                        aliased.result_var = destination.clone();
                        updated.insert(aliased);
                    }
                }
            }
            output.pending_conditional_releases = updated;
        }
    }
    null_join_route::transfer(
        &node.instruction,
        &null_on_path,
        &before_pointers,
        &null_correlated,
        &mut output,
    );
    null_join_route::transfer_value_guards(
        &node.instruction,
        &before_active_value_guards,
        &before_negated_value_guards,
        &before_value_guard_correlated,
        &before_guard_cleared_null,
        &mut output,
    );
    released_binding_route::transfer(
        &node.instruction,
        &before_pointers,
        &before_resources,
        &before_released_bindings,
        &before_escaped_bindings,
        &mut output,
    );
    container_publication::link_member::retain(&node.instruction, &mut output);
    container_publication::carried_link::retain(&node.instruction, &mut output);
    slot_move_route::after(node, &mut output, &context.traversal.scalars);
    // Card OUT-SLOT-CALL-WRITE-ALIASING (rule 11r(8)): a call that may write
    // caller memory leaves no bound out slot as it was, except the slots its
    // own `Out` positions state it writes.
    let fresh_slot_places: BTreeSet<&str> = if context.out_slot_call_write.is_some() {
        context
            .sanctioned
            .iter()
            .copied()
            .filter(|place| {
                output.pointers.get(*place).is_some_and(|pointer| {
                    !pointer.unknown
                        && pointer.derivation.is_identity()
                        && pointer.targets.len() == 1
                        && pointer.targets.iter().all(|site| {
                            !context.caller_sites.contains(site)
                                && kind_of(&context.site_kinds, *site).is_heap()
                        })
                })
            })
            .collect()
    } else {
        BTreeSet::new()
    };
    if let Some(frame) = &context.out_slot_call_write {
        match frame.check_call(node.line, &node.instruction, &fresh_slot_places) {
            out_slot_call_write::CallCheck::Poison => {
                let written = out_slot_call_write::call_bearing(&node.instruction)
                    .into_iter()
                    .flat_map(|applied| applied.out_places)
                    .collect::<BTreeSet<_>>();
                for place in &context.sanctioned {
                    if written.contains(place) {
                        continue;
                    }
                    if let Some(pointer) = output.pointers.get_mut(*place) {
                        pointer.unknown = true;
                        pointer.may_be_null = true;
                    }
                }
            }
            out_slot_call_write::CallCheck::KeepUnderBorrowFrame => {
                let written = out_slot_call_write::call_bearing(&node.instruction)
                    .into_iter()
                    .flat_map(|applied| applied.out_places)
                    .collect::<BTreeSet<_>>();
                let kept_bound_slot = context.sanctioned.iter().any(|place| {
                    !written.contains(place)
                        && output
                            .pointers
                            .get(*place)
                            .is_some_and(|pointer| !pointer.unknown)
                });
                if kept_bound_slot {
                    context.out_slot_borrow_frame_used.set(true);
                }
            }
            out_slot_call_write::CallCheck::Keep => {}
        }
    }
    // Card OUT-SLOT-DIRECT-GLOBAL-STORE: a direct by-name mention of a
    // non-automatic object (other than a pointer-free read) in the slot's own
    // body may overwrite caller memory (e.g. `r(&g)` followed by `g = 0`).
    if let Some(frame) = &context.out_slot_call_write
        && frame.direct_global_writes(node.line)
    {
        for place in &context.sanctioned {
            if let Some(pointer) = output.pointers.get_mut(*place) {
                pointer.unknown = true;
                pointer.may_be_null = true;
            }
        }
    }
    // Card MK-EVENT-CELL-CROSS-FUNCTION (rule 38c): a call that may reach a
    // record with a fact forwards it under its protocol, or refuses. A
    // cell-bearing call is rule 38's own.
    if !output.cell_protocols.is_empty()
        && let LegacyInstruction::ContractCall {
            function: callee,
            arguments,
            nested,
            retention,
            contract,
            ..
        } = &node.instruction
        && retention.as_ref().is_none_or(|r| r.cells.is_none())
    {
        let unread = !nested.is_empty() || arguments.iter().any(Option::is_none);
        let named = arguments.iter().flatten().cloned().collect::<Vec<_>>();
        // Card CELL-PROTOCOL-PER-END-GUARDS (rule 38f): the actuals at a
        // released position name the holders this call releases.
        let released = arguments
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                matches!(
                    contract.parameters.get(*index),
                    Some(ResourceParameterMode::Released { .. })
                )
            })
            .filter_map(|(_, name)| name.clone())
            .collect::<Vec<_>>();
        let probe = output.clone();
        let names = |root: &super::descriptor_cells_route::ProtocolRoot, name: &String| match root {
            super::descriptor_cells_route::ProtocolRoot::Name(formal) => name == formal,
            super::descriptor_cells_route::ProtocolRoot::Site(site) => probe
                .pointers
                .get(name)
                .is_none_or(|pointer| pointer.unknown || pointer.targets.contains(site)),
        };
        let releases = |root: &super::descriptor_cells_route::ProtocolRoot| {
            released.iter().any(|name| match root {
                super::descriptor_cells_route::ProtocolRoot::Name(formal) => name == formal,
                super::descriptor_cells_route::ProtocolRoot::Site(site) => {
                    probe.pointers.get(name).is_some_and(|pointer| {
                        !pointer.unknown
                            && pointer.targets.len() == 1
                            && pointer.targets.contains(site)
                    })
                }
            })
        };
        // Card CELL-PROTOCOL-RELEASE-WINDOW-FRAMES (rule 38g): the frame
        // over a record of every callee the call runs.
        let callees = std::iter::once(callee.as_str())
            .chain(nested.iter().map(|call| call.function.as_str()))
            .collect::<Vec<_>>();
        let frame_of = |record: &str| {
            super::cell_frames_route::call_standing(
                &context.cell_frames,
                callees.iter().copied(),
                record,
            )
        };
        // A call handed only the record's own cell numbers (rule 38c's
        // close, `close(r->CELL)`) is handed no pointer that could reach it.
        let names_exactly =
            |root: &super::descriptor_cells_route::ProtocolRoot, base: &str| match root {
                super::descriptor_cells_route::ProtocolRoot::Name(formal) => base == formal,
                super::descriptor_cells_route::ProtocolRoot::Site(site) => {
                    probe.pointers.get(base).is_some_and(|pointer| {
                        !pointer.unknown
                            && pointer.targets.len() == 1
                            && pointer.targets.contains(site)
                    })
                }
            };
        let cell_numbers_only = |root: &super::descriptor_cells_route::ProtocolRoot,
                                 record: &str| {
            let cells = context.cell_frames.cells.get(record);
            !unread
                && !arguments.is_empty()
                && arguments.iter().flatten().all(|actual| {
                    actual.split_once("->").is_some_and(|(base, path)| {
                        names_exactly(root, base) && cells.is_some_and(|cells| cells.contains(path))
                    })
                })
        };
        if context.new_record_guards.newborn_fills.contains(&node_id) {
            super::descriptor_cells_route::touch_newborn_fill(
                |root| !releases(root) && (unread || named.iter().any(|name| names(root, name))),
                &mut output,
            );
        } else {
            super::descriptor_cells_route::touch(
                function,
                node.line,
                |root| unread || named.iter().any(|name| names(root, name)),
                releases,
                super::descriptor_cells_route::CallFrames {
                    callee,
                    standing: frame_of,
                    cell_numbers_only,
                },
                &mut output,
                diagnostics,
            );
        }
    }
    // Card NEW-RECORD-CELL-GUARD-NOT-CHECKED (rule 38c): attach initial
    // protocol facts to a newly allocated raw record after `touch` on the
    // allocating call itself.
    if let LegacyInstruction::ContractCall {
        destination: Some(dest),
        ..
    } = &node.instruction
        && let Some(pointer) = output.pointers.get(dest)
        && !pointer.unknown
        && pointer.targets.len() == 1
        && let Some(&site) = pointer.targets.iter().next()
    {
        if let Some(birth) = context.new_record_guards.births.get(&node_id) {
            super::descriptor_cells_route::record_new_record(site, birth, &mut output);
        } else if let Some(&zeroed) = context.new_record_guards.untyped_births.get(&node_id) {
            output.raw_record_sites.insert(site, zeroed);
        }
    }
    if context.lookup_tracking {
        lookup_route::after(node, &mut output, lookup_result, lookup_store);
    }
    // Card DETACH-RESULT-WRAPPER-COMPOSITION (rule 33).
    if let Some(selection) = &context.selection {
        selection_route::materialize(node, &mut output, selection);
    }
    in_place_custody::forget_witnesses(&node.instruction, &mut output, writes_scalar);
    in_place_custody::record_witness(&node.instruction, &mut output);
    // Card MK-EVENT-DESCRIPTOR-QUANT (rule 38): the call's result witnesses
    // its creations' class until the name is written.
    super::descriptor_cells_route::forget_witnesses(&node.instruction, &mut output, writes_scalar);
    if let LegacyInstruction::ContractCall {
        retention: Some(retention),
        destination,
        ..
    } = &node.instruction
        && let Some(cells) = &retention.cells
    {
        super::descriptor_cells_route::record_witness(cells, destination.as_deref(), &mut output);
    }
    output
}

#[allow(clippy::too_many_arguments)]
pub(super) fn transfer_dispatch(
    function: &str,
    node_id: usize,
    node: &LegacyCfgNode,
    state: AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    context: &TransferContext<'_>,
    alias: &NodeAliasFacts,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> AbstractState {
    let decided = decide_offset_return(node, &state);
    let node = decided.as_ref().unwrap_or(node);
    let base = |node: &LegacyCfgNode,
                state: AbstractState,
                diagnostics: &mut BTreeSet<LegacyDiagnostic>| {
        transfer_base(
            function,
            node,
            state,
            acquisition_lines,
            context,
            alias,
            diagnostics,
        )
    };
    // Card OUT-SLOT-MEMBER-THEN-FRESH (rule 96): an object handed to a call
    // spends its owned-member states.
    let mut state = state;
    super::member_move_out::spend_at_call(&mut state, &node.instruction);
    super::member_move_out::guard_owned_overwrite(
        function,
        node.line,
        &mut state,
        &node.instruction,
        diagnostics,
    );
    match &node.instruction {
        // Card OUT-SLOT-MEMBER-THEN-FRESH (rule 96): the move-out, else the
        // read's own lowering.
        LegacyInstruction::MoveOut {
            destination,
            base: owner,
            member,
            site,
            stated,
            fallback,
        } => match super::member_move_out::decide(
            function,
            &mut state,
            destination,
            owner,
            member,
            *stated,
            context,
        ) {
            Some(taken) => super::member_move_out::apply(state, destination, taken, *site),
            // The read's own lowering, dispatched in full.
            None => transfer_dispatch(
                function,
                node_id,
                &with_instruction(node, fallback),
                state,
                acquisition_lines,
                context,
                alias,
                diagnostics,
            ),
        },
        // Card W45-SUB-OBJECT-STORES.
        LegacyInstruction::SelfInitCall {
            function: callee,
            base: actual,
            fallback,
        } => {
            if self_link_init::admits(&state, actual, context.allow_self_init_frame) {
                context.record_applied_contract(callee);
                let mut state = state;
                state.forget_guard_facts();
                state
            } else {
                base(
                    &LegacyCfgNode {
                        instruction: *fallback.clone(),
                        ..node.clone()
                    },
                    state,
                    diagnostics,
                )
            }
        }
        LegacyInstruction::TrackedSelfInit {
            function: callee,
            base: root,
            path,
            writes,
            protected_fields,
            compatible_roots,
            access,
            fallback,
        } => {
            if let Some(output) = tracked_self_init::apply(&state, root).or_else(|| {
                tracked_self_init::apply_frame(
                    &state,
                    root,
                    protected_fields,
                    compatible_roots,
                    context,
                )
            }) {
                let mut checked = BTreeSet::new();
                let read_state = base(&with_instruction(node, access), state.clone(), &mut checked);
                if checked.is_empty() && read_state == state {
                    context.record_applied_contract(callee);
                    // Card LERI-HELD-AND-LINK-MEMBER-PREMISES (gateway rule
                    // 46): the body's own initialisation of a link record.
                    let mut output = output;
                    container_publication::link_member::record_initialisation(
                        &mut output,
                        root,
                        path,
                        writes,
                    );
                    return output;
                }
            }
            base(&with_instruction(node, fallback), state, diagnostics)
        }
        LegacyInstruction::SubObjectStore { .. } => {
            sub_object_store::transfer(function, node, state, context, alias, diagnostics, &base)
        }
        // MEMBER-EFFECT-STORES hook (rule 38k): begin. A hand-off store's
        // flow; its fallback (the gate's refusal, or W45's sub-object store
        // it was read over) is dispatched in full.
        LegacyInstruction::PointerStore { store, .. }
            if store.value == crate::member_handoff::HANDOFF =>
        {
            let dispatch =
                |node: &LegacyCfgNode,
                 state: AbstractState,
                 diagnostics: &mut BTreeSet<LegacyDiagnostic>| {
                    transfer_dispatch(
                        function,
                        node_id,
                        node,
                        state,
                        acquisition_lines,
                        context,
                        alias,
                        diagnostics,
                    )
                };
            super::member_handoff_route::transfer(
                function,
                node,
                state,
                diagnostics,
                &base,
                &dispatch,
            )
        }
        // MEMBER-EFFECT-STORES hook (rule 38k): end
        // Card CG11-POINTER-VALUED-STORES (rule 10v) and
        // CG10-OWNED-OUT-MEMBER-TRACKED-OWNER (rule 72 extended).
        LegacyInstruction::PointerStore { .. } => pointer_store_flow::transfer(
            function,
            node,
            state,
            &context.caller_sites,
            diagnostics,
            &base,
        ),
        LegacyInstruction::ElementStore {
            base: array,
            index,
            call,
            source,
            fallback,
        } => {
            let Some(owner) = context.collection_owners().owner(&state, array) else {
                return base(&with_instruction(node, fallback), state, diagnostics);
            };
            let place = crate::indexed_collection::place_spelling(array, &index.term());
            let (mut state, slot) = match (call, source) {
                (None, None) => (state, Some(crate::indexed_collection::Slot::Null)),
                (Some(call), None) => {
                    let call_node = with_instruction(node, call);
                    let mut state = state;
                    // The inner call is a call like any other: it may not be
                    // handed a collection that still owes an element.
                    refuse_collection_owner_uses(function, &call_node, &mut state, diagnostics);
                    let mut state = base(&call_node, state, diagnostics);
                    let slot = take_element_result(&mut state, &place, &context.site_kinds);
                    (state, slot)
                }
                (None, Some(source_name)) => {
                    let mut state = state;
                    match take_named_element(&mut state, array, &owner, source_name, context) {
                        Some(slot) => (state, Some(slot)),
                        None => {
                            // Card W43-COLLECTION-NAME-STORE: when the named
                            // source does not resolve to a single live,
                            // non-aliased, frame-acquired pointer-carried
                            // identity, keep the fallback refusal (and withdraw
                            // any existing collection ranges on `owner`).
                            if state.collections.contains_key(&owner) {
                                state
                                    .collections
                                    .insert(owner, crate::indexed_collection::Collection::Unknown);
                            }
                            return base(&with_instruction(node, fallback), state, diagnostics);
                        }
                    }
                }
                (Some(_), Some(_)) => {
                    unreachable!("element store carries at most one of `call` and `source`")
                }
            };
            let stored = slot.is_some_and(|slot| {
                with_collection(&mut state, &owner, |ranges, facts| {
                    ranges.store(&index.term(), slot, facts)
                        != crate::indexed_collection::StoreOutcome::Refused
                })
            });
            if !stored {
                refuse_element(function, node.line, &place, owner, &mut state, diagnostics);
            }
            if let crate::indexed_collection::IndexSpelling::PostIncrement(counter) = index {
                step_collections(&mut state, counter);
            }
            state
        }
        LegacyInstruction::ElementRelease {
            base: array,
            index,
            callee,
            nullable,
            kind,
            fallback,
        } => {
            let Some(owner) = context.collection_owners().owner(&state, array) else {
                // Card AG1-FORMAL-ARRAY-ELEMENTS-RELEASED: fail-closed
                // admission of releasing elements of a never-bound formal
                // pointer array in a top-level counted loop.
                if crate::formal_array_element_release::runtime_admitted(
                    context
                        .formal_array_element_releases
                        .admits_release(node_id),
                    !state.pointers.contains_key(array),
                ) {
                    context.record_applied_contract(callee);
                    return state;
                }
                return base(&with_instruction(node, fallback), state, diagnostics);
            };
            let mut state = state;
            let place = crate::indexed_collection::place_spelling(array, &index.term());
            let mut accused = false;
            let released = with_collection(&mut state, &owner, |ranges, facts| {
                match ranges.release(&index.term(), *kind, facts) {
                    crate::indexed_collection::ReleaseOutcome::Released { may_be_null } => {
                        *nullable || !may_be_null
                    }
                    crate::indexed_collection::ReleaseOutcome::Null => *nullable,
                    crate::indexed_collection::ReleaseOutcome::Again(_)
                    | crate::indexed_collection::ReleaseOutcome::KindMismatch { .. } => {
                        accused = true;
                        false
                    }
                    crate::indexed_collection::ReleaseOutcome::Refused => false,
                }
            });
            if released || accused {
                context.record_applied_contract(callee);
            }
            if accused {
                // A `double_release` or `kind_mismatched_release` candidate,
                // reported from the settled states by `report_collection_violations`.
                // The ranges are kept as they were, so the settled state still
                // shows the element released (or still live on kind mismatch);
                // the path supports no further custody claim.
                state.unmodeled = true;
            } else if !released {
                refuse_element(function, node.line, &place, owner, &mut state, diagnostics);
            }
            state
        }
        LegacyInstruction::BranchOnElementNull {
            base: array,
            index,
            fallback,
            ..
        } => {
            let Some(owner) = context.collection_owners().owner(&state, array) else {
                // Card AG1-FORMAL-ARRAY-ELEMENTS-RELEASED: optional null guard
                // on `arr[i]` before an admitted formal-array element release.
                if crate::formal_array_element_release::runtime_admitted(
                    context
                        .formal_array_element_releases
                        .admits_null_branch(node_id),
                    !state.pointers.contains_key(array),
                ) {
                    return state;
                }
                return base(&with_instruction(node, fallback), state, diagnostics);
            };
            let mut state = state;
            let place = crate::indexed_collection::place_spelling(array, &index.term());
            let mut released = false;
            let decided = [true, false].into_iter().all(|assume_null| {
                let mut probe = state.clone();
                with_collection(&mut probe, &owner, |ranges, facts| {
                    match ranges.test_null(&index.term(), assume_null, facts) {
                        crate::indexed_collection::TestOutcome::Refined
                        | crate::indexed_collection::TestOutcome::Infeasible => true,
                        crate::indexed_collection::TestOutcome::Released(_) => {
                            released = true;
                            false
                        }
                        crate::indexed_collection::TestOutcome::Refused => false,
                    }
                })
            });
            if released {
                // A `use_after_release` candidate, reported from the settled
                // states; the ranges are kept, as for a second release.
                state.unmodeled = true;
            } else if !decided {
                refuse_element(function, node.line, &place, owner, &mut state, diagnostics);
            }
            state
        }
        LegacyInstruction::CountedLoopStep { index } => {
            let mut state = state;
            state.pointers.remove(index);
            step_collections(&mut state, index);
            state
        }
        LegacyInstruction::CountedLoopEntry { index, decrement } => {
            let mut state = state;
            match decrement {
                None => {
                    if state.index_zero.contains(index) {
                        state.counted_entry_zero.insert(index.clone());
                    }
                }
                Some(snapshot) => {
                    let upper = if let Some(target) = state.index_eq.get(index).cloned() {
                        if let crate::indexed_collection::Term::Var {
                            name: target_name,
                            offset: 0,
                        } = &target
                        {
                            let index_term = crate::indexed_collection::Term::var(index);
                            let owners = state.collections.keys().cloned().collect::<Vec<_>>();
                            for owner in owners {
                                if let Some(crate::indexed_collection::Collection::Known(
                                    mut ranges,
                                )) = state.collections.get(&owner).cloned()
                                    && ranges.mentions(target_name)
                                    && !ranges.mentions(index)
                                    && ranges.substitute(target_name, &index_term, &state)
                                {
                                    state.collections.insert(
                                        owner,
                                        crate::indexed_collection::Collection::Known(ranges),
                                    );
                                }
                            }
                        }
                        target
                    } else {
                        let snap = crate::indexed_collection::Term::var(snapshot);
                        state.index_eq.insert(index.clone(), snap.clone());
                        snap
                    };
                    let owners = state.collections.keys().cloned().collect::<Vec<_>>();
                    for owner in owners {
                        if let Some(crate::indexed_collection::Collection::Known(mut ranges)) =
                            state.collections.get(&owner).cloned()
                            && ranges.mentions(index)
                        {
                            ranges.insert_empty_released_at_var(index, &upper);
                            state.collections.insert(
                                owner,
                                crate::indexed_collection::Collection::Known(ranges),
                            );
                        }
                    }
                }
            }
            state
        }
        LegacyInstruction::CountedLoopHeader { .. }
        | LegacyInstruction::DecrementLoopHeader { .. } => state,
        _ => {
            let mut state = state;
            if !state.collections.is_empty() {
                refuse_collection_owner_uses(function, node, &mut state, diagnostics);
            }
            let mut output = base(node, state, diagnostics);
            if !context.collection_names.is_empty() {
                // The zero fact of a collection name: `NAME = 0` sets it, any
                // other write by name drops it.
                forget_written_bounds(&node.instruction, &mut output);
                if let LegacyInstruction::Clear { destination } = &node.instruction
                    && context.collection_names.contains(destination)
                {
                    output.index_zero.insert(destination.clone());
                }
                for site in instruction_produced_sites(&node.instruction) {
                    retire_reacquired_collection(&mut output, site);
                }
            }
            output
        }
    }
}

/// One node with another instruction (an element operation's inner call or
/// its fallback refusal), at the same line and with the same successors.
pub(super) fn with_instruction(
    node: &LegacyCfgNode,
    instruction: &LegacyInstruction,
) -> LegacyCfgNode {
    LegacyCfgNode {
        instruction: instruction.clone(),
        ..node.clone()
    }
}

/// The abstract sites an instruction creates, including those of an element
/// store's inner call.
pub(crate) fn instruction_produced_sites(instruction: &LegacyInstruction) -> Vec<usize> {
    match instruction {
        LegacyInstruction::Acquire { site, .. } => vec![*site],
        // Card OUT-SLOT-MEMBER-THEN-FRESH: a stated move-out's site.
        LegacyInstruction::MoveOut { site, fallback, .. } => std::iter::once(*site)
            .chain(instruction_produced_sites(fallback))
            .collect(),
        LegacyInstruction::InteriorMoveOut { site, .. } => vec![*site],
        // Card W45-CONTAINER-ROOT-REACH: a foreign unlink's element site.
        LegacyInstruction::ContractCall {
            produced_sites,
            container,
            ..
        } => produced_sites
            .iter()
            .copied()
            .chain(container.iter().flat_map(|operands| {
                container_publication::foreign_sites(operands).collect::<Vec<_>>()
            }))
            .collect(),
        LegacyInstruction::ElementStore {
            call: Some(call), ..
        } => instruction_produced_sites(call),
        // Card W45-SUB-OBJECT-STORES: a stored call's sites.
        LegacyInstruction::SubObjectStore {
            value: sub_object_store::StoredValue::Call(call),
            ..
        } => instruction_produced_sites(call),
        // Card CG10-OWNED-OUT-MEMBER-TRACKED-OWNER (rule 72 extended): a
        // tracked-owner out-slot delivery's fresh site.
        LegacyInstruction::PointerStore { store, .. } => store
            .tracked_out
            .as_ref()
            .map(|delivery| vec![delivery.site])
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Shift every site an instruction creates (card W43-INDEXED-RESOURCE-
/// COLLECTIONS keeps the recursion combiner's disjointness for inner calls).
pub(crate) fn offset_produced_sites(instruction: &mut LegacyInstruction, offset: usize) {
    match instruction {
        LegacyInstruction::Acquire { site, .. } => *site += offset,
        LegacyInstruction::MoveOut { site, fallback, .. } => {
            *site += offset;
            offset_produced_sites(fallback, offset);
        }
        LegacyInstruction::InteriorMoveOut { site, .. } => *site += offset,
        LegacyInstruction::ContractCall {
            produced_sites,
            container,
            ..
        } => {
            for site in produced_sites {
                *site += offset;
            }
            // Card W45-CONTAINER-ROOT-REACH: a foreign unlink's element site.
            if let Some(operands) = container {
                container_publication::offset_foreign_sites(operands, offset);
            }
        }
        LegacyInstruction::ElementStore {
            call: Some(call), ..
        } => offset_produced_sites(call, offset),
        // Card W45-SUB-OBJECT-STORES: a stored call's sites.
        LegacyInstruction::SubObjectStore {
            value: sub_object_store::StoredValue::Call(call),
            ..
        } => offset_produced_sites(call, offset),
        // Card CG10-OWNED-OUT-MEMBER-TRACKED-OWNER (rule 72 extended): shift
        // a tracked-owner out-slot delivery's site.
        LegacyInstruction::PointerStore { store, .. } => {
            if let Some(delivery) = &mut store.tracked_out {
                delivery.site += offset;
            }
        }
        _ => {}
    }
}

/// Take the acquired element out of its temporary binding: the one fresh
/// identity the inner call bound at `place`, with its nullability. Its site
/// leaves the resource map, because its custody now belongs to the collection.
/// `None` when the call bound anything else.
pub(super) fn take_element_result(
    state: &mut AbstractState,
    place: &str,
    site_kinds: &BTreeMap<usize, ResourceKind>,
) -> Option<crate::indexed_collection::Slot> {
    let binding = state.pointers.remove(place)?;
    let site = match binding
        .targets
        .iter()
        .copied()
        .collect::<Vec<_>>()
        .as_slice()
    {
        [site] if !binding.unknown && binding.derivation.is_identity() => *site,
        _ => {
            mark_unresolved_effect(state, &binding);
            return None;
        }
    };
    if state.resources.get(&site) != Some(&LIVE) || state.unresolved_effect_sites.contains(&site) {
        mark_unresolved_effect(state, &binding);
        return None;
    }
    let kind = kind_of(site_kinds, site);
    let may_be_null = binding.may_be_null || state.nullable_sites.remove(&site);
    state.resources.remove(&site);
    released_binding_route::remove_site(state, site);
    state.conditional_replacements.remove(&site);
    for alias in state.pointers.values_mut() {
        if alias.targets.remove(&site) {
            alias.unknown = true;
            alias.may_be_null = true;
        }
    }
    Some(crate::indexed_collection::Slot::Live {
        kind,
        may_be_null,
        sites: BTreeSet::from([site]),
    })
}

/// Card **W43-COLLECTION-NAME-STORE** &
/// **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: take an owned
/// pointer-carried element from a named pointer binding `source` and retire
/// `source` into a refusal-bearing state (`Invalid::CollectionStored`).
///
/// Admitted only when `source` resolves to a single live, non-aliased,
/// frame-acquired pointer-carried identity with no external custody relations.
/// On admission, removes `site` from `state.resources`, removes `source` from
/// `state.pointers`, and marks `source` in `state.invalidated` so every later
/// read of `source` refuses until `source` is rebound. On refusal, leaves
/// `state` unchanged and returns `None` so the caller keeps the fallback.
pub(super) fn take_named_element(
    state: &mut AbstractState,
    array: &str,
    owner: &crate::indexed_collection::CollectionOwner,
    source: &str,
    context: &TransferContext<'_>,
) -> Option<crate::indexed_collection::Slot> {
    if source == array || state.invalidated.contains_key(source) {
        return None;
    }
    if state.borrows.contains_key(source)
        || state
            .borrows
            .values()
            .any(|records| records.iter().any(|record| record.parent == source))
        || state.lookup_aliases.contains(source)
        || state.arena_borrowed.contains_key(source)
        || state.multi_parent_borrows.contains_key(source)
    {
        return None;
    }
    let binding = state.pointers.get(source)?;
    if binding.unknown || !binding.derivation.is_identity() || binding.targets.len() != 1 {
        return None;
    }
    let site = *binding.targets.first()?;
    let kind = kind_of(&context.site_kinds, site);
    let kind_admitted = kind.carrier() == qcore_schemas::contract::ResourceCarrier::Pointer
        && kind != ResourceKind::Reference;
    if matches!(
        owner,
        crate::indexed_collection::CollectionOwner::HeapSite(owner_site) if *owner_site == site
    ) || !is_new_site(&context.not_new, site)
        || !kind_admitted
        || state.resources.get(&site) != Some(&LIVE)
        || state.unresolved_effect_sites.contains(&site)
    {
        return None;
    }
    // Non-aliased: no other live pointer binding (identity or derived) may
    // target `site`.
    if state
        .pointers
        .iter()
        .any(|(other, pointer)| other != source && pointer.targets.contains(&site))
    {
        return None;
    }
    // No other custody structure may reference `site`.
    if state
        .collections
        .contains_key(&crate::indexed_collection::CollectionOwner::HeapSite(site))
        || state.contained.contains_key(&site)
        || state
            .contained
            .values()
            .any(|children| children.contains(&site))
        || state.field_links.contains_key(&site)
        || state
            .field_links
            .values()
            .any(|fields| fields.values().any(|children| children.contains(&site)))
        || state.published.contains(&site)
        || state.published_may.contains(&site)
        || state.references.contains_key(&site)
        || state.conditional_replacements.contains_key(&site)
        || state
            .conditional_replacements
            .values()
            .any(|targets| targets.contains(&site))
        || state.retained.iter().any(|(held, by)| {
            held.site() == Some(site)
                || matches!(by, crate::retained_by::HeldBy::Site(holder) if *holder == site)
        })
    {
        return None;
    }
    let may_be_null = binding.may_be_null || state.nullable_sites.remove(&site);
    state.pointers.remove(source);
    state.resources.remove(&site);
    released_binding_route::remove_site(state, site);
    state.invalidated.insert(
        source.to_owned(),
        slot_move_route::Invalid::CollectionStored,
    );
    Some(crate::indexed_collection::Slot::Live {
        kind,
        may_be_null,
        sites: BTreeSet::from([site]),
    })
}

/// Run `operation` on the known ranges of `owner`'s collection (an absent one
/// is all unfilled) under this state's scalar facts, and write the ranges
/// back. An `Unknown` collection answers `false` without running it.
pub(super) fn with_collection(
    state: &mut AbstractState,
    owner: &crate::indexed_collection::CollectionOwner,
    operation: impl FnOnce(
        &mut crate::indexed_collection::Ranges,
        &dyn crate::indexed_collection::Scalars,
    ) -> bool,
) -> bool {
    if state.collection_vacuous {
        return true;
    }
    let mut ranges = match state.collections.get(owner).cloned().unwrap_or_default() {
        crate::indexed_collection::Collection::Known(ranges) => ranges,
        crate::indexed_collection::Collection::Unknown => return false,
    };
    let answer = operation(&mut ranges, state);
    state.collections.insert(
        owner.clone(),
        crate::indexed_collection::Collection::Known(ranges),
    );
    answer
}

/// An element operation whose base resolved but whose ranges could not be
/// proved: `UnknownAlias` on the element place, and the collection is
/// `Unknown` from here on. The path supports no custody claim.
pub(super) fn refuse_element(
    function: &str,
    line: usize,
    place: &str,
    owner: crate::indexed_collection::CollectionOwner,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::UnknownAlias {
            variable: place.to_owned(),
        },
    });
    state
        .collections
        .insert(owner, crate::indexed_collection::Collection::Unknown);
}

/// The modeled `name++` of an index or counter: forget its scalar fact and
/// rename every collection bound `name + k` to `name + (k - 1)`.
pub(super) fn step_collections(state: &mut AbstractState, name: &str) {
    state.pointers.remove(name);
    state.index_bounds.remove(name);
    state.clamped_zero.remove(name);
    state.index_zero.remove(name);
    state.index_eq.remove(name);
    state.index_eq.retain(|_, v| v.name() != Some(name));
    for bounds in state.index_bounds.values_mut() {
        bounds.retain(|bound| bound.name() != Some(name));
    }
    let owners = state.collections.keys().cloned().collect::<Vec<_>>();
    for owner in owners {
        if let Some(crate::indexed_collection::Collection::Known(mut ranges)) =
            state.collections.get(&owner).cloned()
            && ranges.mentions(name)
        {
            ranges.step(name, state);
            state
                .collections
                .insert(owner, crate::indexed_collection::Collection::Known(ranges));
        }
    }
}

/// Card **W43-COLLECTION-LOOP-SHAPES**: step every collection mentioning `name`
/// for `name--` on the body edge of `while (name-- > 0)`. On iteration 1
/// (`first_iter_upper = Some(upper)`), inserts the empty `[name + 1, upper)`
/// released segment so releasing `v[name]` merges into `[name, upper)`.
pub(super) fn step_dec_collections(
    state: &mut AbstractState,
    name: &str,
    first_iter_upper: Option<&crate::indexed_collection::Term>,
) {
    state.pointers.remove(name);
    state.index_bounds.remove(name);
    state.clamped_zero.remove(name);
    state.index_zero.remove(name);
    state.counted_entry_zero.remove(name);
    state.index_eq.remove(name);
    state.index_eq.retain(|_, v| v.name() != Some(name));
    for bounds in state.index_bounds.values_mut() {
        bounds.retain(|bound| bound.name() != Some(name));
    }
    let owners = state.collections.keys().cloned().collect::<Vec<_>>();
    for owner in owners {
        if let Some(crate::indexed_collection::Collection::Known(mut ranges)) =
            state.collections.get(&owner).cloned()
            && ranges.mentions(name)
        {
            ranges.step_dec(name, state);
            if let Some(upper) = first_iter_upper {
                ranges.insert_empty_released_at(name, upper);
            }
            state
                .collections
                .insert(owner, crate::indexed_collection::Collection::Known(ranges));
        }
    }
}

/// Whether `instruction` may write the scalar `name` other than by a modeled
/// step. Every name a collection bound reads is a slot no other lvalue
/// designates (the classifier's premise), so only a write *by name* reaches
/// it: a rebinding, or a refusal whose frame does not spare it. For a member
/// bound `"base->field"`, any rebinding/release/call-use of `base` or any
/// store/unmodeled instruction invalidates it.
pub(super) fn writes_scalar(instruction: &LegacyInstruction, name: &str) -> bool {
    if let Some((base, _field)) = name.split_once("->") {
        if rebound_names(instruction).contains(&base) {
            return true;
        }
        if let Some(readings) = pointer_store_flow::readings(instruction) {
            return readings.iter().any(|reading| writes_scalar(reading, name));
        }
        return match instruction {
            LegacyInstruction::Release { source } => source == base,
            LegacyInstruction::ContractCall { arguments, .. } => arguments
                .iter()
                .flatten()
                .any(|arg| arg == base || arg.starts_with(&format!("{base}->"))),
            LegacyInstruction::ScalarMemberStore { .. }
            | LegacyInstruction::AggregateStore { .. }
            | LegacyInstruction::SubObjectStore { .. }
            | LegacyInstruction::PointerStore { .. }
            | LegacyInstruction::Unknown { .. } => true,
            LegacyInstruction::IndirectScalarAccess { frame: Some(_), .. } => true,
            _ => false,
        };
    }
    if rebound_names(instruction).contains(&name) {
        return true;
    }
    // Card CG11 (rule 10v): either reading of a pointer store may run.
    if let Some(readings) = pointer_store_flow::readings(instruction) {
        return readings.iter().any(|reading| writes_scalar(reading, name));
    }
    match instruction {
        LegacyInstruction::Unknown { writes, .. } => writes.poisons(name),
        LegacyInstruction::IndirectScalarAccess {
            frame: Some(frame), ..
        } => frame.poisons(name),
        _ => false,
    }
}

/// A write to a scalar a collection bound or an index fact reads: the
/// collection is `Unknown` and the fact is dropped.
pub(super) fn forget_written_bounds(instruction: &LegacyInstruction, state: &mut AbstractState) {
    let owners = state.collections.keys().cloned().collect::<Vec<_>>();
    for owner in owners {
        let written = match state.collections.get(&owner) {
            Some(crate::indexed_collection::Collection::Known(ranges)) => ranges
                .points()
                .iter()
                .filter_map(crate::indexed_collection::Term::name)
                .any(|name| writes_scalar(instruction, name)),
            _ => false,
        };
        if written {
            state
                .collections
                .insert(owner, crate::indexed_collection::Collection::Unknown);
        }
    }
    state
        .index_bounds
        .retain(|name, _| !writes_scalar(instruction, name));
    state
        .clamped_zero
        .retain(|name| !writes_scalar(instruction, name));
    state
        .index_zero
        .retain(|name| !writes_scalar(instruction, name));
    state
        .counted_entry_zero
        .retain(|name| !writes_scalar(instruction, name));
    state.index_eq.retain(|name, bound| {
        !writes_scalar(instruction, name)
            && bound.name().is_none_or(|b| !writes_scalar(instruction, b))
    });
    for bounds in state.index_bounds.values_mut() {
        bounds.retain(|bound| {
            bound
                .name()
                .is_none_or(|name| !writes_scalar(instruction, name))
        });
    }
}

/// A site acquired again (an allocation inside a loop) is a new array: its
/// elements are unfilled. If the old array may still owe an element, that
/// obligation cannot be followed, so the collection is `Unknown` instead.
pub(super) fn retire_reacquired_collection(state: &mut AbstractState, site: usize) {
    let owner = crate::indexed_collection::CollectionOwner::HeapSite(site);
    let Some(collection) = state.collections.get(&owner) else {
        return;
    };
    if collection.may_owe(state) {
        state
            .collections
            .insert(owner, crate::indexed_collection::Collection::Unknown);
    } else {
        state.collections.remove(&owner);
    }
}

/// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: a collection that may still owe
/// an element is handed to a call only to be released (the element
/// obligations are then checked at the exits) or consumed (they leave with
/// it, as a member link's do). Any other position — a borrow, an owned or
/// stored parameter, a reallocation — could move, overwrite or release
/// elements the ranges do not see, so it refuses with `UnknownAlias` before
/// the call's own effects apply, and the collection is `Unknown`.
pub(super) fn refuse_collection_owner_uses(
    function: &str,
    node: &LegacyCfgNode,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let LegacyInstruction::ContractCall {
        arguments,
        contract,
        nested,
        ..
    } = &node.instruction
    else {
        return;
    };
    let calls = std::iter::once((arguments, contract)).chain(
        nested
            .iter()
            .map(|nested| (&nested.arguments, &nested.contract)),
    );
    let mut refused = Vec::new();
    for (arguments, contract) in calls {
        for (index, argument) in arguments.iter().enumerate() {
            let Some(place) = argument.as_deref() else {
                continue;
            };
            let transfers = matches!(
                contract.parameters.get(index),
                Some(
                    ResourceParameterMode::Released { .. }
                        | ResourceParameterMode::ReleasedIfHeap { .. }
                        | ResourceParameterMode::Consumed { .. }
                )
            ) && !matches!(
                contract.result,
                ResourceReturnMode::Reallocated { parameter, .. } if parameter == index
            );
            if transfers {
                continue;
            }
            let Some(binding) = state.pointers.get(place) else {
                continue;
            };
            for site in &binding.targets {
                let owner = crate::indexed_collection::CollectionOwner::HeapSite(*site);
                if state
                    .collections
                    .get(&owner)
                    .is_some_and(|collection| collection.may_owe(state))
                {
                    refused.push((place.to_owned(), owner));
                }
            }
        }
    }
    for (place, owner) in refused {
        refuse_element(function, node.line, &place, owner, state, diagnostics);
    }
}

pub(super) fn transfer_base(
    function: &str,
    node: &LegacyCfgNode,
    mut state: AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    context: &TransferContext<'_>,
    // C02-P-ALIAS: the may-alias facts on entry to this node, precomputed by
    // [`alias_facts`]. Read only; nothing here writes them, which is what keeps
    // the custody work list scheduled exactly as it was before this card.
    alias: &NodeAliasFacts,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> AbstractState {
    let decided = decide_offset_return(node, &state);
    let node = decided.as_ref().unwrap_or(node);
    // The old route stays authoritative wherever it discharges. Only its
    // flow refusal consults the independently read scalar plan. Both probes
    // start from the same state and isolate every observable they can move:
    // state, diagnostics, null-premise frames and the consultation log. These
    // scalar instructions allocate no site and invoke no call.
    if let Some(candidate) = scalar_precedence::alternative(&node.instruction) {
        let probe = |instruction: LegacyInstruction| {
            let saved = qcore_schemas::contract_consultation::snapshot();
            let mut local = BTreeSet::new();
            let probe_node = LegacyCfgNode {
                instruction,
                ..node.clone()
            };
            let (output, premises) = crate::null_premise::collecting(|| {
                transfer_base(
                    function,
                    &probe_node,
                    state.clone(),
                    acquisition_lines,
                    context,
                    alias,
                    &mut local,
                )
            });
            qcore_schemas::contract_consultation::restore(&saved);
            (output, local, premises)
        };
        let original = probe(scalar_precedence::original(&node.instruction));
        let (output, local, premises) = if original.1.is_empty() {
            original
        } else {
            let typed = probe(candidate.clone());
            if typed.1.is_empty() { typed } else { original }
        };
        diagnostics.extend(local);
        for premise in premises {
            crate::null_premise::note(function, premise.line, &premise.variable);
        }
        return output;
    }
    // A slot name denotes the caller's original pointer only while that
    // formal is unchanged. Tracking its reassignment would need pointer-to-
    // pointer alias analysis; reject it rather than writing a fictitious slot.
    let destination = match &node.instruction {
        LegacyInstruction::Acquire { destination, .. }
        | LegacyInstruction::Alias { destination, .. }
        | LegacyInstruction::OpaqueValue { destination, .. }
        | LegacyInstruction::VaArgPointer { destination }
        | LegacyInstruction::ForgetScalar { destination }
        | LegacyInstruction::PointerStep { destination, .. }
        | LegacyInstruction::Clear { destination } => Some(destination.as_str()),
        LegacyInstruction::ContractCall { destination, .. }
        | LegacyInstruction::IndirectScalarAccess { destination, .. } => destination.as_deref(),
        _ => None,
    };
    let changes_slot_identity = |place: &str| {
        context
            .sanctioned
            .iter()
            .any(|slot| slot.strip_prefix('*') == Some(place))
    };
    let overwritten = destination.is_some_and(changes_slot_identity)
        || match &node.instruction {
            LegacyInstruction::ContractCall {
                arguments,
                contract,
                ..
            } => contract
                .parameters
                .iter()
                .zip(arguments)
                .any(|(mode, argument)| {
                    matches!(mode, ResourceParameterMode::Out { .. })
                        && argument.as_deref().is_some_and(changes_slot_identity)
                }),
            _ => false,
        };
    if overwritten {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line: node.line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: "reassignment of an out-parameter pointer".to_owned(),
            },
        });
        for pointer in state.pointers.values_mut() {
            pointer.unknown = true;
            pointer.may_be_null = true;
        }
        return state;
    }
    // CTWIN-RESIDUALS, shape `CTWIN-PUBLISH-OUT`: a declared `Out` slot whose
    // actual *is* one of those objects acquires the resource directly into it.
    // That is the `Acquire` arm below seen from the callee's side — the
    // identity is published at the moment it is created — and it was measured
    // invisible: `y_fill(&g_published); y_release(g_published);` was `Safe`
    // with no diagnostic, the publish-then-free hazard in the out shape, and
    // the same body without the release reported a `Leak` the projection is in
    // no position to claim. Refused *before* the call's effects apply, so no
    // site exists to carry forward.
    if let LegacyInstruction::ContractCall {
        arguments,
        contract,
        ..
    } = &node.instruction
        && let Some(place) = contract
            .parameters
            .iter()
            .zip(arguments)
            .filter(|(mode, _)| matches!(mode, ResourceParameterMode::Out { .. }))
            .filter_map(|(_, argument)| argument.as_deref())
            .find(|argument| context.publications.destinations.contains(*argument))
    {
        let place = place.to_owned();
        // The call's declared effects never apply, so no identity it names may
        // keep a residual claim: a `Released` argument would otherwise stay
        // live to the exit and be reported as a leak the call was going to
        // discharge. Marking exactly the arguments' own identities keeps an
        // unrelated resource's residual intact.
        let named = arguments
            .iter()
            .flatten()
            .filter_map(|argument| state.pointers.get(argument).cloned())
            .collect::<Vec<_>>();
        for pointer in &named {
            mark_unresolved_effect(&mut state, pointer);
        }
        reject_publication(function, node.line, &place, &mut state, diagnostics);
        return state;
    }
    // CTWIN-PUBLISH: a store of an identity *this body* holds into an object
    // that outlives the call is a publication this projection does not model.
    // Checked here, before any effect of the instruction applies, and
    // flow-sensitively: naming such a destination is not the refusal, storing
    // a tracked identity into it is. See [`reject_publication`] for why both
    // directions are withdrawn rather than an escape recorded, and
    // [`crate::publication`] for how the destination set is read.
    if let Some(place) =
        destination.filter(|place| context.publications.destinations.contains(*place))
    {
        let published = match &node.instruction {
            // The value is whatever `source` denotes here — **any** identity
            // this projection tracks, caller-held or body-acquired.
            //
            // Card CTWIN-RESIDUALS withdrew the caller-held exclusion card
            // CTWIN-PUBLISH left open as `CTWIN-PUBLISH-BORROWED`, on a
            // measured ground rather than a wider notion of safety: a body that
            // publishes a *borrowed* formal was `Safe` with no diagnostic, so
            // W4 published `Borrowed` as its summary for that formal, and a
            // caller that acquired, called it and released was `Safe` too —
            // which is the wave-16 headline body with one level of indirection
            // through a helper, and the rule that refuses it inlined must
            // refuse it composed. `Borrowed` asserts that the caller's
            // obligations are unchanged across the call, and a publication
            // falsifies exactly that. The faithful alternative modes —
            // `Escaped`, `Consumed` — are the escape model CTWIN-PUBLISH §3
            // proved promotes, so the only fail-closed answer is withdrawal.
            //
            // The rule therefore reads no provenance, exactly as it reads no
            // per-site status: a formal the projection tracks no identity for
            // still publishes nothing, so a body analyzed with no entry custody
            // keeps its pre-existing answer.
            // Card W43-INDEX-TRAVERSAL: a stepped pointer into a tracked
            // object stored into such a destination publishes that object's
            // interior exactly as a copy publishes it.
            // Card W43-DESCRIPTOR-RESOURCE-TRACKING: a declared scalar that
            // holds a tracked descriptor is custody, so the scalar-source
            // exemption does not cover it.
            LegacyInstruction::Alias { source, .. }
            | LegacyInstruction::PointerStep { source, .. }
                if !context.publications.scalar_sources.contains(source)
                    || carries_integer_identity(&state, source, &context.site_kinds) =>
            {
                state
                    .pointers
                    .get(source)
                    .filter(|pointer| !pointer.targets.is_empty())
                    .cloned()
            }
            // An acquisition bound directly to such an object publishes it at
            // the moment it is created. Refused *before* the site exists, so
            // there is nothing to carry forward.
            LegacyInstruction::Acquire { .. } => Some(AbstractPointer::default()),
            LegacyInstruction::ContractCall { contract, .. } => {
                (!matches!(contract.result, ResourceReturnMode::None))
                    .then(AbstractPointer::default)
            }
            // `Clear` stores the null constant and `OpaqueValue` a value this
            // function never tracks; neither publishes a resource identity.
            _ => None,
        };
        if let Some(pointer) = published {
            // The published identities carry an unresolved effect from here on,
            // exactly as an unresolved callee effect does: the projection can
            // no longer say whether they are released, so a residual leak that
            // *depends on* this publication stays `Unknown` instead of being
            // reported as a validated violation (the w4-nullable-removal rule).
            mark_unresolved_effect(&mut state, &pointer);
            reject_publication(function, node.line, place, &mut state, diagnostics);
            return state;
        }
    }
    // A store through a pointer is modeled only where the contract in force
    // declares that slot an out parameter. `ContractCall` handles its own
    // destination below, because a call whose result carries no custody never
    // touched the slot in the first place.
    if let LegacyInstruction::Alias {
        destination,
        source: _,
    }
    | LegacyInstruction::Clear { destination } = &node.instruction
        && is_indirect_place(destination)
        && !context.sanctioned.contains(destination.as_str())
    {
        // Card CB-1 (rule 74q): the stored identities, widened bindings
        // included, carry an unresolved effect past the refusal.
        let stored = match &node.instruction {
            LegacyInstruction::Alias { source, .. } => {
                unsanctioned_store_sink::stored_sites(&state, state.pointers.get(source))
            }
            _ => BTreeSet::new(),
        };
        reject_unsanctioned_store(function, node.line, destination, &mut state, diagnostics);
        unsanctioned_store_sink::withhold(&mut state, &stored);
        return state;
    }
    // Card W43-LIBC-RESULT-ALIAS: a derived pointer stored through a sanctioned
    // out slot would be observed at the exit as delivering its base's
    // identity, which a W4 summary could then publish as fresh `Out` custody.
    // The store is refused and the slot left as it was.
    if let LegacyInstruction::Alias {
        destination,
        source,
    } = &node.instruction
        && is_indirect_place(destination)
        && let Some(pointer) = state
            .pointers
            .get(source)
            .filter(|pointer| !pointer.derivation.is_identity())
            .cloned()
    {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line: node.line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: destination.clone(),
            },
        });
        mark_unresolved_effect(&mut state, &pointer);
        return state;
    }
    // Forwarded Out arguments denote indirect writes just like *out = value.
    // A local alias or an unbound pointer must never gain a fabricated slot.
    if let LegacyInstruction::ContractCall {
        arguments,
        contract,
        ..
    } = &node.instruction
    {
        for (mode, argument) in contract.parameters.iter().zip(arguments) {
            if !matches!(mode, ResourceParameterMode::Out { .. })
                && argument.as_deref().is_some_and(changes_slot_identity)
            {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line: node.line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: "out-slot pointer passed without a modeled Out effect".into(),
                    },
                });
                for pointer in state.pointers.values_mut() {
                    pointer.unknown = true;
                    pointer.may_be_null = true;
                }
                return state;
            }
            if matches!(mode, ResourceParameterMode::Out { .. })
                && let Some(place) = argument
                && is_indirect_place(place)
                && !context.sanctioned.contains(place.as_str())
            {
                reject_unsanctioned_store(function, node.line, place, &mut state, diagnostics);
                return state;
            }
        }
    }
    // O04-READ-BOUND: every admitted bound *read* of an aggregate member
    // requires the same flow-sensitive premise as a store, plus the member
    // actually carrying the field link an admitted store recorded. A read
    // through a released, escaped, refuted, ambiguous, nullable or caller-held
    // aggregate refuses and poisons the path, and so does a member this body
    // never linked or whose binding no longer agrees with its link. This is the
    // C00 premise in its read direction.
    if let LegacyInstruction::ContractCall {
        aggregate_reads,
        aggregate_consumed,
        aggregate_addresses,
        container,
        ..
    } = &node.instruction
        && let Some(owner) = aggregate_reads
            .iter()
            .find(|place| {
                !bound_read_resolves(&state, place, &context.caller_sites)
                    && !(!aggregate_consumed.contains(*place)
                        && crate::aggregate_store::place_owner(place).is_some_and(|owner| {
                            bound_untracked_store_address_route::borrowed_member_address_admitted(
                                &state,
                                owner,
                                context.bound_untracked_roots.contains(owner),
                            )
                        }))
            })
            .and_then(|place| crate::aggregate_store::place_owner(place))
            // O04-B09B10: the same C00 premise for a member *address*. The
            // member itself carries no link — it is declared with no `*` — so
            // only the aggregate's own liveness is required, not a field link.
            .or_else(|| {
                aggregate_addresses
                    .iter()
                    .map(String::as_str)
                    .find(|owner| {
                        resolved_aggregate_owner(&state, owner, &context.caller_sites).is_none()
                            // Card W45-FB-RETRY-LIFETIME: the unlink of an
                            // object this path published is the one use of a
                            // published object's member address.
                            && !container_publication::unlinks_published(
                                container.as_deref(),
                                owner,
                                &state,
                            )
                            // Card R135-2 (rule 118): single-hop `&owner->field`
                            // at a declared `Borrowed` formal through a
                            // bound-untracked root (rule 11d premise).
                            && !bound_untracked_store_address_route::borrowed_member_address_admitted(
                                &state,
                                owner,
                                context.bound_untracked_roots.contains(*owner),
                            )
                    })
            })
    {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line: node.line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: owner.to_owned(),
            },
        });
        // Card W45-FB-BACKLOG-CUSTODY: the refused call hands on what its
        // contract says it may move (`refused_operands::withdraw_refused_call`),
        // before the bindings are poisoned: the actuals at custody positions,
        // the entries of its container effects, and the bound reads it takes.
        // A `Borrowed` read the contract moves nothing through is not handed
        // on: the refusal is about the read's liveness, not the call's effect.
        refused_operands::withdraw_refused_call(
            &mut state,
            refused_call_hand_ons(&node.instruction),
        );
        for pointer in state.pointers.values_mut() {
            pointer.unknown = true;
            pointer.may_be_null = true;
        }
        return state;
    }
    // Card FQ-05 (RETURN-CALL-ACTUAL-NULL-UNTRACKED-ROOT, gateway rule 74va):
    // every never-bound root dereferenced by a C02-P borrowed call actual
    // (`ROOT -> FIELD` or chain) carries family S's base obligation, checked
    // before the call's effects without suppressing them. On the derived-return
    // CFG (rule 119) the bases are read through the same view family S reads
    // them through, so a clean name-only derived base (the summarised formal,
    // seeded possibly-null) resolves here exactly as it does for `ic->f + 1`.
    if let LegacyInstruction::ContractCall {
        borrowed_actual_bases,
        ..
    } = &node.instruction
        && !borrowed_actual_bases.is_empty()
    {
        let view = (!context.exact_return_bases.is_empty())
            .then(|| {
                super::derived_member_return::read_view(
                    &state,
                    &context.derived_bases,
                    borrowed_actual_bases,
                    std::iter::empty::<&str>(),
                    |base| transfer::null_join_route::refuses_premise(&state, base),
                )
            })
            .flatten();
        let read_state = view.as_ref().unwrap_or(&state);
        for base in borrowed_actual_bases {
            let resolves = null_premise_route::base_resolves(function, node.line, read_state, base)
                || context.traversal.custody_free.is_const_cursor(base);
            if !resolves {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line: node.line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: base.clone(),
                    },
                });
            }
        }
    }
    // C02-P-ALIAS: every modeled read of a pointer this rule relates to another
    // declared name refuses when that peer was released on this path and
    // neither discharge applies. Reported before the instruction's own effects,
    // which still apply unchanged: this can only add an `UnknownAlias`, never
    // suppress a leak or a double release.
    super::source_record_reads::require(
        function,
        node,
        &state,
        &context.not_new,
        alias,
        &context.owned_members_used,
        diagnostics,
    );
    match &node.instruction {
        LegacyInstruction::ContractCall { alias_reads, .. } => require_unaliased_reads(
            function,
            node.line,
            alias_reads,
            &state,
            &context.not_new,
            alias,
            diagnostics,
        ),
        LegacyInstruction::OpaqueValue {
            alias_read: Some(read),
            ..
        } => require_unaliased_reads(
            function,
            node.line,
            std::slice::from_ref(read),
            &state,
            &context.not_new,
            alias,
            diagnostics,
        ),
        LegacyInstruction::ScalarMemberStore {
            alias_read: Some(read),
            ..
        } => require_unaliased_reads(
            function,
            node.line,
            std::slice::from_ref(read),
            &state,
            &context.not_new,
            alias,
            diagnostics,
        ),
        LegacyInstruction::IndirectScalarAccess { alias_reads, .. } => require_unaliased_reads(
            function,
            node.line,
            alias_reads,
            &state,
            &context.not_new,
            alias,
            diagnostics,
        ),
        _ => {}
    }
    // W42-INDIRECT-ACCESS: a scalar destination store dereferences its base.
    // Require one settled live identity after the may-alias obligation above,
    // without mutating any projection map.  Every declined shape has already
    // retained the lexical refusal; this is the flow-sensitive refusal for the
    // one typed shape the classifier lowered explicitly.
    if let LegacyInstruction::ScalarMemberStore { base, .. } = &node.instruction
        && (base_is_const_dropped(&state, base)
            || (!scalar_member_store_base_resolves(&state, base)
                && !bound_untracked_store_address_route::scalar_member_store_admitted(
                    &state,
                    base,
                    context.bound_untracked_roots.contains(base),
                )))
    {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line: node.line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: base.clone(),
            },
        });
        // The unresolved dereference refuses this function, but the typed
        // statement still writes only a scalar field from a scalar-only RHS.
        // It cannot rebind any pointer or resource identity, so retain the
        // incoming frame and keep later residual/double-release evidence.
        return state;
    }
    // Card W44-INDIRECT-CALL-ARGUMENT-ACCESS: the second half of an admitted
    // call actual's obligation. When a `pointer_bases` actual is refused
    // because it owns sub-custody (e.g. a same-TU struct destructor guarded by
    // `member_release::guard_unit_callees`), the `UnknownAlias` refusal keeps
    // the function `Unknown` while withdrawing the owned child sites from
    // false-positive leak reporting (the callee may release those fields; the
    // base itself is not withdrawn).
    if let LegacyInstruction::ArgumentReads {
        names,
        pointer_bases,
        pointer_places,
    } = &node.instruction
    {
        let refused = call_argument_access::refused_reads(
            &state,
            &context.site_kinds,
            names,
            pointer_bases,
            pointer_places,
        );
        let mut sub_custody_children = BTreeSet::new();
        for variable in refused {
            if pointer_bases.contains(&variable)
                && let Some(pointer) = state.pointers.get(&variable)
            {
                for &site in &pointer.targets {
                    if let Some(fields) = state.field_links.get(&site) {
                        sub_custody_children.extend(fields.values().flatten().copied());
                    }
                    if let Some(children) = state.contained.get(&site) {
                        sub_custody_children.extend(children.iter().copied());
                    }
                }
            }
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line: node.line,
                kind: LegacyDiagnosticKind::UnknownAlias { variable },
            });
        }
        if !sub_custody_children.is_empty() {
            refused_operands::withdraw(&mut state, &sub_custody_children);
        }
        return state;
    }
    // W43-INDIRECT-ACCESS-GENERAL: every base the typed scalar statement
    // dereferences must pass the dereference obligation here, after the
    // may-alias obligations above. A slot an out-parameter contract sanctions
    // is never written by this route: it keeps the out-slot machinery's own
    // decision, so a `*B` store naming one refuses. Admitted or refused, the
    // statement writes only a scalar, so every projection map is preserved;
    // the one effect is forgetting the scalar destination's old fact.
    if let LegacyInstruction::IndirectScalarAccess {
        bases,
        destination,
        frame,
        chains,
        borrowed_destination,
        readback,
        alias_reads,
        ..
    } = &node.instruction
    {
        // Card W43-RESULT-ALIAS-CONST-WRITE marks a typed member store in
        // `frame`; only the `const_dropped` check below reads that mark.
        let writes = frame.is_some();
        let frame = RefusedWrites::through_pointer(frame);
        // Keep the original instruction and all read obligations. A checked
        // borrowed view can expose only name-only inference sites, and only
        // after the original-state alias obligation has discharged.
        let mut alias_failures = BTreeSet::new();
        if node.lookup_read.is_some() {
            require_unaliased_reads(
                function,
                node.line,
                alias_reads,
                &state,
                &context.not_new,
                alias,
                &mut alias_failures,
            );
        }
        let view = alias_failures
            .is_empty()
            .then(|| lookup_route::read_view(node, &state, &context.derived_bases))
            .flatten()
            .or_else(|| {
                (alias_failures.is_empty()
                    && frame.is_none()
                    && node.lookup_read.is_none()
                    && !context.exact_return_bases.is_empty())
                .then(|| {
                    super::derived_member_return::read_view(
                        &state,
                        &context.derived_bases,
                        bases,
                        chains.iter().map(|chain| chain.root.as_str()),
                        |base| transfer::null_join_route::refuses_premise(&state, base),
                    )
                })
                .flatten()
            });
        let read_state = view.as_ref().unwrap_or(&state);
        let mut read_failed = !alias_failures.is_empty();
        diagnostics.extend(alias_failures);
        // Card CG12-VOID-VIEW-READBACK (rule 11j): the member's identity,
        // read on the state entering the node, where the readback resolves.
        let read_back = readback
            .as_deref()
            .filter(|_| *borrowed_destination)
            .and_then(|place| {
                void_view_route::readback_binding(function, node.line, &state, place, context)
            });
        for base in bases {
            let slot = format!("*{base}");
            let sanctioned = context.sanctioned.contains(slot.as_str());
            // Card NULL-SAFETY-PROPERTY (rule 14n): a premised base is read
            // non-null here, under a named premise.
            // A sanctioned out-slot `*B` is never *written* by this route
            // (`frame.is_some()`), but a read-only access (`frame.is_none()`,
            // e.g. passing `*output` to `memcpy(*output, src, len)`) is valid
            // once `*output` itself resolves as a live non-null pointer.
            // Card W43-RESULT-ALIAS-CONST-WRITE: a write through a pointer
            // (`writes`) whose derivation chain dropped `const` may
            // modify read-only/const storage (C11 6.7.3p6) and must refuse
            // fail-closed (`Unknown`, never `Safe`); read-only accesses
            // remain admitted.
            let const_dropped_write = writes && base_is_const_dropped(read_state, base);
            let resolves = !const_dropped_write
                && if sanctioned {
                    frame.is_none()
                        && null_premise_route::base_resolves(function, node.line, read_state, &slot)
                } else {
                    null_premise_route::base_resolves(function, node.line, read_state, base)
                        || (frame.is_none() && context.traversal.custody_free.is_const_cursor(base))
                };
            if !resolves {
                read_failed = true;
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line: node.line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: base.clone(),
                    },
                });
            }
        }
        // Card W44-INDIRECT-CHAIN-ACCESS: every pointer a member chain reads
        // through keeps its own obligation; the decision is
        // `indirect_chain_access::chain_resolves`, over this state read-only.
        for chain in chains {
            if let Err(variable) =
                null_premise_route::chain_resolves_premised(function, node.line, read_state, chain)
            {
                // Card W45-MEMBER-RELEASE-CHAINS: a formal root seeded as a
                // live `caller_site` during W4 destructor summary derivation
                // has no in-body store for its guarded intermediate links.
                // When the formal is live, non-null, identity-derived, owns no
                // field link for the first link, and no prefix was stored NULL,
                // the intermediate links read as untracked (matching 1-hop
                // `B->F` member release).
                let formal_member_release_ok = context
                    .member_release_chain_roots
                    .get(&node.line)
                    .is_some_and(|roots| roots.contains(&chain.root))
                    && chain.dereferenced_root
                    && !chain.links.is_empty()
                    && read_state.pointers.get(&chain.root).is_some_and(|ptr| {
                        !ptr.unknown
                            && !ptr.may_be_null
                            && ptr.derivation.is_identity()
                            && ptr.targets.len() == 1
                            && ptr.targets.iter().all(|&site| {
                                context.caller_sites.contains(&site)
                                    && !read_state.nullable_sites.contains(&site)
                                    && !read_state.unresolved_effect_sites.contains(&site)
                                    && read_state.resources.get(&site) == Some(&LIVE)
                                    && read_state
                                        .field_links
                                        .get(&site)
                                        .and_then(|fields| fields.get(&chain.links[0]))
                                        .is_none()
                            })
                    })
                    && !read_state.pointers.contains_key(&chain.prefix(1))
                    && (1..=chain.links.len())
                        .all(|k| !read_state.null_member_places.contains(&chain.prefix(k)));
                if !formal_member_release_ok {
                    read_failed = true;
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line: node.line,
                        kind: LegacyDiagnosticKind::UnknownAlias { variable },
                    });
                }
            }
        }
        let lookup_binding = if !read_failed && view.is_some() {
            node.lookup_read.as_ref().map(|description| {
                derive_pointer(
                    state.pointers.get(&description.parent),
                    DerivedExtent::Borrowed,
                    true,
                    true,
                )
            })
        } else {
            None
        };
        let derived_member_binding = if !read_failed
            && *borrowed_destination
            && frame.is_none()
            && lookup_binding.is_none()
            && read_back.is_none()
        {
            super::derived_member_return::borrowed_member_binding(
                &state,
                &context.derived_bases,
                bases,
                chains.iter().map(|chain| chain.root.as_str()),
            )
        } else {
            None
        };
        if let Some(destination) = destination {
            if *borrowed_destination {
                state.pointers.insert(
                    destination.clone(),
                    lookup_binding
                        .or(read_back)
                        .or(derived_member_binding)
                        .unwrap_or(AbstractPointer {
                            targets: BTreeSet::new(),
                            unknown: true,
                            may_be_null: true,
                            derivation: Derivation::Identity,
                        }),
                );
            } else {
                state.pointers.remove(destination);
            }
        }
        if let Some(frame) = frame {
            // Card OUT-PARAMETER-SCALAR-FRAME-PREMISE (rule 11r(7)): a
            // non-character integer or enumeration store through another out
            // formal leaves a pointer out slot as it was, under the listed
            // `effective-type:` premise (C11 6.5p7), which the analysis notes.
            //
            // Similarly, a scalar store with no pointer dereferences at all
            // (`bases.is_empty() && chains.is_empty()`, e.g. local automatic
            // stack array/struct stores like `args[i].kind = ...`), or whose
            // dereferenced bases are all fresh heap allocations created in this
            // function (e.g. `(*output)[n] = '\0'` after `*output = malloc(n + 1)`),
            // writes only into storage disjoint from every caller out-slot.
            let disjoint_scalar_store = chains
                .iter()
                .all(|chain| !chain.dereferenced_root && chain.links.is_empty())
                && ((bases.is_empty()
                    && destination.as_deref().is_none_or(|d| !d.starts_with('*')))
                    || (destination.is_none()
                        && !bases.is_empty()
                        && bases.iter().all(|base| {
                            context
                                .out_slot_call_write
                                .as_ref()
                                .is_some_and(|f| f.is_local_array(base))
                                || state.pointers.get(base).is_some_and(|pointer| {
                                    !pointer.unknown
                                        && pointer.derivation.is_identity()
                                        && pointer.targets.len() == 1
                                        && pointer.targets.iter().all(|site| {
                                            !context.caller_sites.contains(site)
                                                && kind_of(&context.site_kinds, *site).is_heap()
                                        })
                                })
                        })));
            let premised = context
                .effective_type
                .as_ref()
                .filter(|_| destination.is_none());
            for (place, pointer) in state.pointers.iter_mut() {
                if !frame.poisons(place) {
                    continue;
                }
                if disjoint_scalar_store && context.sanctioned.contains(place.as_str()) {
                    continue;
                }
                if premised.is_some_and(|premise| premise.spares(node.line, bases, place)) {
                    crate::legacy_summary::effective_type::note_used();
                    continue;
                }
                pointer.unknown = true;
                pointer.may_be_null = true;
            }
        }
        return state;
    }
    // Card W43-INDEX-TRAVERSAL: `destination = source ± offset`. The result
    // keeps `source`'s targets and is derived from them with an interior
    // extent, so it owns nothing: every custody position refuses or accuses
    // it, and the base's own obligation is untouched. No resource status,
    // marker, containment or field link changes.
    if let LegacyInstruction::PointerStep {
        destination,
        source,
        offset,
    } = &node.instruction
    {
        let before = state.pointers.get(destination).cloned();
        // Card W43-INDEX-TRAVERSAL-STEP-COMPUTED: stepping a released pointer
        // is undefined behavior (C11 6.5.6p8) and a use-after-release; refuse
        // in transfer so `report_indirect_scalar_violations` can accuse a
        // definite released identity over settled states.
        let source_released = state.pointers.get(source).is_some_and(|pointer| {
            pointer.targets.iter().any(|site| {
                state
                    .resources
                    .get(site)
                    .is_some_and(|status| status & RELEASED != 0)
            })
        }) || state
            .multi_parent_borrows
            .get(source)
            .is_some_and(|binding| {
                binding.parent_sites.iter().any(|site| {
                    state
                        .resources
                        .get(site)
                        .is_some_and(|status| status & RELEASED != 0)
                })
            });
        if source_released {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line: node.line,
                kind: LegacyDiagnosticKind::UnknownAlias {
                    variable: source.clone(),
                },
            });
        }
        match state.pointers.get(source).cloned() {
            // Arithmetic on a pointer into an object no reaching path bound
            // stays inside that object: the result is unbound too.
            None => {
                state.pointers.remove(destination);
            }
            Some(pointer) => {
                let stepped = AbstractPointer {
                    derivation: pointer.derivation.step(*offset == StepOffset::Forward),
                    ..pointer
                };
                state.pointers.insert(destination.clone(), stepped);
            }
        }
        // Stepping a name in place must not lose the only name of a live
        // tracked object: `p = malloc(n); p++; free(p - 1);` would otherwise
        // leave the allocation named by nothing but arithmetic the projection
        // does not evaluate, and a later leak or credit would be a guess.
        // Such a step refuses, and the object's fate is left unresolved, so no
        // leak is reported and no release is credited for it.
        if destination == source
            && let Some(before) = before
            && before.derivation.is_identity()
        {
            let lost = before
                .targets
                .iter()
                .copied()
                .filter(|site| {
                    state
                        .resources
                        .get(site)
                        .is_some_and(|status| status & LIVE != 0)
                        && !state.pointers.iter().any(|(name, pointer)| {
                            name != destination
                                && pointer.derivation.is_identity()
                                && pointer.targets.contains(site)
                        })
                        && !state
                            .field_links
                            .values()
                            .any(|fields| fields.values().any(|children| children.contains(site)))
                        && !state
                            .contained
                            .values()
                            .any(|children| children.contains(site))
                })
                .collect::<BTreeSet<_>>();
            if !lost.is_empty() {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line: node.line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: destination.clone(),
                    },
                });
                mark_unresolved_effect(
                    &mut state,
                    &AbstractPointer {
                        targets: lost,
                        ..AbstractPointer::default()
                    },
                );
            }
        }
        return state;
    }
    // O00 blocker B08: every store into an admitted aggregate field requires
    // its aggregate to resolve, here and now, to exactly one live identity
    // *this* body acquired. A released, escaped, refuted, ambiguous, nullable
    // or caller-held aggregate refuses and poisons the path; this is the C00
    // premise in its store direction, checked flow-sensitively rather than
    // syntactically.
    let stored_field = match written_field_place(&node.instruction) {
        None => None,
        Some(place) => {
            let owner = crate::aggregate_store::place_owner(place).unwrap_or_default();
            match resolved_aggregate_owner(&state, owner, &context.caller_sites) {
                Some(site) => {
                    let field = crate::aggregate_store::place_field(place).unwrap_or_default();
                    Some((site, field.to_owned(), place.to_owned()))
                }
                // Card R135-2 (rule 118): scalar-field `AggregateStore` through
                // a bound-untracked root alters no tracked custody site;
                // pointer-field stores are never in `bound_untracked_roots`.
                None if matches!(
                    &node.instruction,
                    LegacyInstruction::AggregateStore { place }
                        if bound_untracked_store_address_route::scalar_member_store_admitted(
                            &state,
                            owner,
                            context.bound_untracked_roots.contains(place),
                        )
                ) =>
                {
                    None
                }
                None => {
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line: node.line,
                        kind: LegacyDiagnosticKind::UnknownAlias {
                            variable: owner.to_owned(),
                        },
                    });
                    // Card CURRENT-CONTEXT-NEW-TRIAGE (rule 5l (6)): the store
                    // is refused before its effect, as a statement of unknown
                    // effect, so what it hands on carries an unresolved effect
                    // (W44-LEAK-PIN-AUDIT's hand-on rule; it reports
                    // `UnknownAlias`, which that rule does not read). Only
                    // withdraws: the node keeps its refusal, so the function
                    // is never `Safe`, and the store is not a discharge.
                    refused_operands::withdraw_refused_call(
                        &mut state,
                        refused_store_hand_ons(&node.instruction),
                    );
                    for pointer in state.pointers.values_mut() {
                        pointer.unknown = true;
                        pointer.may_be_null = true;
                    }
                    return state;
                }
            }
        }
    };
    // Card RULE34-PILOT: the transfer position (route map §10). An admitted
    // contract call's container operands, ordered by the transfer arms around
    // the call's own reading ([`crate::transfer_rules`]; rule 34 moves an
    // element destroyer's unlink before it). A call that declares an unlink of
    // a parameter it releases, which no transfer rule orders (rule 34 off), is
    // refused before any of its effects apply: the host's order would release
    // before unlinking. As for any call whose declared effects never apply, its
    // arguments' own identities lose their residual claim, so a release the
    // call was going to make is never reported as a leak, and every binding is
    // poisoned, as an uncontracted call's refusal poisons them.
    let ordered_container = match &node.instruction {
        LegacyInstruction::ContractCall {
            function: called,
            arguments,
            contract,
            container: Some(operands),
            ..
        } => match crate::transfer_rules::container_order(called, contract, operands) {
            Some(ordered) => Some(ordered),
            None => {
                let named = arguments
                    .iter()
                    .flatten()
                    .filter_map(|argument| state.pointers.get(argument).cloned())
                    .collect::<Vec<_>>();
                for pointer in &named {
                    mark_unresolved_effect(&mut state, pointer);
                }
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line: node.line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: crate::transfer_rules::unordered_destroyer(called),
                    },
                });
                for pointer in state.pointers.values_mut() {
                    pointer.unknown = true;
                    pointer.may_be_null = true;
                }
                return state;
            }
        },
        _ => None,
    };
    match &node.instruction {
        // Decided at entry ([`decide_offset_return`]).
        LegacyInstruction::OffsetReturn { .. } | LegacyInstruction::CallbackFormalCall { .. } => {
            unreachable!(
                "an offset return or callback-formal call is decided at the transfer entry"
            )
        }
        LegacyInstruction::Acquire { destination, site } => {
            widened_out_slot::record_co_live(&mut state, *site);
            state.resources.insert(*site, LIVE);
            state.pointers.insert(
                destination.clone(),
                AbstractPointer {
                    targets: BTreeSet::from([*site]),
                    unknown: false,
                    may_be_null: false,
                    derivation: Derivation::Identity,
                },
            );
        }
        // Card W43-INDEX-TRAVERSAL: a copy of a declared scalar, or of a
        // declared single-level pointer object, that no reaching path bound
        // carries nothing this projection tracks — a scalar has no custody, and
        // an unbound pointer denotes an object no modeled statement bound, the
        // reading an unbound base already gets at a dereference or a `Borrowed`
        // position. The copy is therefore unbound too, rather than an unknown,
        // possibly-null binding with an unresolved-alias refusal. Any later
        // custody use of it (a release, an escape, an `Owned` position) finds
        // no binding and refuses exactly as the source would have.
        // Rule 119 (card R135-3): under derived-result analysis, copying an
        // unbound member of a clean name-only derived base (`thi = ins->thi;`)
        // propagates the derived base to `destination`.
        LegacyInstruction::Alias {
            destination,
            source,
        } if !context.derived_bases.is_empty()
            && !state.pointers.contains_key(source)
            && !is_indirect_place(destination)
            && super::derived_member_return::member_actual_derived_base(
                &state,
                &context.derived_bases,
                source,
            )
            .is_some() =>
        {
            if let Some(derived) = super::derived_member_return::member_actual_derived_base(
                &state,
                &context.derived_bases,
                source,
            ) {
                state.pointers.insert(destination.clone(), derived);
            }
        }
        LegacyInstruction::Alias {
            destination,
            source,
        } if !state.pointers.contains_key(source)
            && ((context.traversal.is_custody_free_scalar(destination)
                && context.traversal.is_custody_free_scalar(source))
                || (context.traversal.pointers.contains(destination)
                    && context.traversal.pointers.contains(source))
                || context
                    .traversal
                    .retained_copies
                    .contains(&(destination.clone(), source.clone()))) =>
        {
            state.pointers.remove(destination);
        }
        // Card THREAD-LOCAL-CUSTODY-FREE-READ (rule 54): a whole read of a
        // thread-local pointer object, or of an automatic local holding one,
        // copied into such a local is a custody-free value, exactly as
        // `pthread_getspecific`'s `return_none` result: the destination holds
        // no binding afterwards, no obligation is created or discharged, and
        // any later custody use of it finds no binding and refuses.
        LegacyInstruction::Alias {
            destination,
            source,
        } if !state.pointers.contains_key(source)
            && context.thread_local_reads.admits_copy(destination, source) =>
        {
            state.pointers.remove(destination);
        }
        // AG2-UNRESOLVED-ALIAS hook (rule 62): begin. A copy whose unbound
        // source carries no identity (a literal, an enumeration constant, or
        // an unbound pointer formal whose copies are only read through)
        // leaves the destination unbound, exactly as the two arms above.
        LegacyInstruction::Alias {
            destination,
            source,
        } if !state.pointers.contains_key(source)
            && context
                .traversal
                .custody_free
                .admits(destination, source)
                .is_some() =>
        {
            state.pointers.remove(destination);
        }
        // Card AG2-LITERAL-OR-CONSTANT-INTO-FORMAL (rule 62): a literal or
        // enumeration constant stored into an unbound, non-custody,
        // non-pointer, non-address-taken by-value scalar formal leaves the
        // formal unbound with no unresolved-identity report. Any bound
        // destination stays on the existing path.
        LegacyInstruction::Alias {
            destination,
            source,
        } if crate::custody_free_copy::admits_scalar_formal_transfer(
            state.pointers.contains_key(source),
            state.pointers.contains_key(destination),
            context
                .traversal
                .custody_free
                .admits_scalar_formal_constant(destination, source),
        ) =>
        {
            state.pointers.remove(destination);
        }
        // AG2-UNRESOLVED-ALIAS hook (rule 62): end
        // R135-4 hook (rule 120): begin. A string-literal fallback into an
        // unbound, read-only pointer formal leaves the formal unbound with no
        // unresolved-identity report. Any bound destination stays on the
        // existing path.
        LegacyInstruction::Alias {
            destination,
            source,
        } if crate::derived_null_premise_literal::admits_transfer(
            state.pointers.contains_key(source),
            state.pointers.contains_key(destination),
            context
                .traversal
                .custody_free
                .admits_literal_fallback(destination, source),
        ) =>
        {
            state.pointers.remove(destination);
        }
        // R135-4 hook (rule 120): end
        LegacyInstruction::Alias {
            destination,
            source,
        } => {
            let pointer = state.pointers.get(source).cloned().unwrap_or_else(|| {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line: node.line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: source.clone(),
                    },
                });
                AbstractPointer {
                    targets: BTreeSet::new(),
                    unknown: true,
                    may_be_null: true,
                    derivation: Derivation::Identity,
                }
            });
            state.pointers.insert(destination.clone(), pointer);
        }
        LegacyInstruction::Clear { destination } => {
            state.pointers.insert(
                destination.clone(),
                AbstractPointer {
                    may_be_null: true,
                    ..AbstractPointer::default()
                },
            );
        }
        LegacyInstruction::Release { source }
            if kind_mismatch(&state, source, ResourceKind::Heap, &context.site_kinds) =>
        {
            refuse_kind_mismatch(
                function,
                node.line,
                source,
                ResourceParameterMode::Released { nullable: false },
                &mut state,
                diagnostics,
            );
        }
        LegacyInstruction::Escape { source }
            if kind_mismatch(&state, source, ResourceKind::Heap, &context.site_kinds) =>
        {
            refuse_kind_mismatch(
                function,
                node.line,
                source,
                ResourceParameterMode::Consumed { nullable: false },
                &mut state,
                diagnostics,
            );
        }
        LegacyInstruction::Release { source } => {
            check_event_registration_on_release(
                function,
                node.line,
                source,
                &mut state,
                acquisition_lines,
                diagnostics,
            );
            apply_resource_action(
                function,
                node.line,
                source,
                &mut state,
                acquisition_lines,
                diagnostics,
                false,
                false,
            );
        }
        LegacyInstruction::ExactFormalReturn { source, parameter } => {
            exact_formal_return::apply(
                &mut state,
                source,
                *parameter,
                &context.exact_return_bases,
                diagnostics,
                function,
                node.line,
            );
        }
        LegacyInstruction::DerivedMemberReturn { base, kind } => {
            let null_joined = transfer::null_join_route::refuses_premise(&state, base);
            super::derived_member_return::apply(
                &mut state,
                base,
                *kind,
                &context.derived_bases,
                null_joined,
                diagnostics,
                function,
                node.line,
            );
        }
        LegacyInstruction::Escape { source } => {
            apply_resource_action(
                function,
                node.line,
                source,
                &mut state,
                acquisition_lines,
                diagnostics,
                true,
                false,
            );
        }
        // Card W43-RESULT-ALIAS-RETURNED. Under an entry whose result is
        // derived from a borrowed formal, returning a derived binding over that
        // formal's name-only site hands the caller the non-owning relation the
        // summary states and escapes nothing: no status changes and no
        // obligation of this body is discharged. `observe_exit` reports it and
        // the summary check decides it. Every other binding keeps the rule
        // below, which refuses a derived escape.
        LegacyInstruction::EscapeIfOwned { source }
            if state.pointers.get(source).is_some_and(|pointer| {
                !pointer.unknown
                    && matches!(pointer.derivation, Derivation::Derived { .. })
                    && pointer.targets.len() == 1
                    && pointer
                        .targets
                        .iter()
                        .all(|site| context.derived_bases.contains(site))
            }) => {}
        // K5-LOCAL-ORIGIN-ALIASES hook (rule 77): begin. Returning a local
        // that only holds loads from untracked objects, with an untracked
        // binding, escapes nothing: rule 10k (2)'s exit for `return R->F;`.
        LegacyInstruction::EscapeIfOwned { source }
            if super::borrowed_path_local_route::return_escapes_nothing(
                &state,
                source,
                &context.traversal.borrowed_path,
            ) => {}
        // K5-LOCAL-ORIGIN-ALIASES hook (rule 77): end
        // Card CG10-UNTRACKED-ALIAS-RETURN: returning an eligible automatic
        // pointer local under rule 77a's conditions (target-free, no rooted
        // place, no reaching path refused, nothing tracked), holding only
        // loads (no interior address, arithmetic or static root), when the function
        // does not have an owned-return custody contract escapes nothing.
        LegacyInstruction::EscapeIfOwned { source }
            if super::untracked_null_test_route::return_decides(
                &state,
                source,
                &context.traversal,
                context.owned_return_contract,
            ) => {}
        // QCore.ConstScalarCursor: returning an unbound read-only `const` scalar
        // byte-pointer cursor escapes no owned resource.
        LegacyInstruction::EscapeIfOwned { source }
            if !state.pointers.contains_key(source)
                && context.traversal.custody_free.is_const_cursor(source) => {}
        LegacyInstruction::EscapeIfOwned { source } => {
            // Card W43-INDEX-TRAVERSAL & W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE:
            // returning a declared non-descriptor scalar whose binding carries
            // no target (a counter's zero fact) returns no custody, exactly as
            // returning one with no binding does. A descriptor-carrying `int`
            // (in `descriptor_names`) is never read as a custody-free scalar.
            let scalar_fact = context.traversal.is_custody_free_scalar(source)
                && state
                    .pointers
                    .get(source)
                    .is_some_and(|pointer| pointer.targets.is_empty());
            // Card NULLABLE-LAZY-CONSTRUCTOR-IN-LOOP (rule 74d): a resolved
            // binding whose only obstacle is that it may be null is refused
            // as that, with the same marking.
            let nullable_return = state.pointers.contains_key(source)
                && !scalar_fact
                && !context.result_nullable
                && !context.formal_names.contains(source)
                && super::nullable_return_route::refuse(
                    function,
                    node.line,
                    source,
                    &mut state,
                    diagnostics,
                );
            let consumed_return = state.pointers.contains_key(source)
                && !scalar_fact
                && !nullable_return
                && refuse_return_of_consumed(function, node.line, source, &mut state, diagnostics);
            if state.pointers.contains_key(source)
                && !scalar_fact
                && !nullable_return
                && !consumed_return
            {
                // Card NEW-RECORD-CELL-GUARD-NOT-CHECKED (rule 38c): if this
                // function returns a protocol record and `source` holds a site
                // allocated into an untyped local (`void *p = malloc(...)`),
                // attach any protocol not already established on that site.
                if !context.new_record_guards.return_protocols.is_empty()
                    && let Some(pointer) = state.pointers.get(source).cloned()
                {
                    for site in pointer.targets {
                        if let Some(&zeroed) = state.raw_record_sites.get(&site) {
                            super::descriptor_cells_route::attach_return_protocols(
                                site,
                                zeroed,
                                &context.new_record_guards.return_protocols,
                                &mut state,
                            );
                        }
                    }
                }
                apply_resource_action(
                    function,
                    node.line,
                    source,
                    &mut state,
                    acquisition_lines,
                    diagnostics,
                    true,
                    // Returning a possibly-null place is an unresolved alias
                    // unless this function's own result mode already obliges
                    // its callers to null-check what they get back.
                    context.result_nullable,
                );
            }
        }
        LegacyInstruction::ContractCall {
            function: called,
            destination,
            arguments,
            contract,
            produced_sites,
            // All revalidated above, before any effect of this call applies.
            aggregate_reads: _,
            aggregate_consumed: _,
            aggregate_addresses: _,
            alias_reads: _,
            nested,
            // Ordered above, at the transfer position.
            container: _,
            retention,
            scalar_actuals: _,
            reallocation_reads,
            member_release_actuals: _,
            characterised_touched: _,
            borrowed_actual_bases: _,
        } => {
            // Card FLB-SDS-REALLOC-CONTRACTS (rule 109): a reallocating call
            // whose other actual names the reallocated object is refused.
            super::realloc_co_actual_route::check(
                function,
                node.line,
                called,
                arguments,
                contract,
                reallocation_reads,
                &mut state,
                diagnostics,
            );
            // The objects whose member custody this call's declaration
            // states (member-path states or release arms), decided by the
            // callback route after the call's own effects.
            let member_stated = retention
                .as_ref()
                .and_then(|operands| operands.callbacks.as_deref())
                .map(callback_route::member_stated_objects)
                .unwrap_or_default();
            // Card O04-TRACE: the admitted nested call's declared effects, in
            // order, before the enclosing call's. It produces nothing, so its
            // produced-site vector is empty by construction.
            for nested in nested {
                context.record_applied_contract(&nested.function);
                apply_contract_call(
                    function,
                    node.line,
                    &nested.function,
                    None,
                    &nested.arguments,
                    &nested.contract,
                    &[],
                    &mut state,
                    acquisition_lines,
                    &context.site_kinds,
                    &BTreeSet::new(),
                    diagnostics,
                );
            }
            // Card W48-SCHED-CLEANUP-PRODUCTION (rule 34, asked at the
            // transfer position since RULE34-PILOT): an element destroyer's
            // unlink, before the call's own reading, so that the declared
            // release ends the custody the unlink took.
            let (destroyers, container) = match ordered_container {
                Some((before, after)) => (Some(before), Some(after)),
                None => (None, None),
            };
            // Card LERI-HELD-FORMAL-LINK-OBLIGATION (rule 91 (5)): the
            // call's entry link preconditions, against the state before it.
            container_publication::carried_link::check_preconditions(
                function,
                node.line,
                called,
                arguments,
                contract,
                &mut state,
                diagnostics,
            );
            if let Some(operands) = destroyers
                .as_ref()
                .filter(|operands| !operands.0.is_empty())
            {
                container_publication::apply_destroyers(
                    function,
                    node.line,
                    called,
                    operands,
                    &mut state,
                    diagnostics,
                );
            }
            let container = container.as_ref().filter(|operands| !operands.0.is_empty());
            let unsanctioned = destination
                .as_deref()
                .filter(|place| is_indirect_place(place) && !context.sanctioned.contains(place));
            match unsanctioned {
                // A result that carries no custody never wrote the slot, so
                // the call's parameter effects still apply and the unmodeled
                // destination is simply ignored — the pre-out-slot behavior.
                Some(_) if matches!(contract.result, ResourceReturnMode::None) => {
                    context.record_applied_contract(called);
                    apply_contract_call(
                        function,
                        node.line,
                        called,
                        None,
                        arguments,
                        contract,
                        produced_sites,
                        &mut state,
                        acquisition_lines,
                        &context.site_kinds,
                        &member_stated,
                        diagnostics,
                    );
                }
                // Custody would be created in a place this analysis cannot
                // account for: refuse the whole call. Card
                // OWNED-CONSTRUCTOR-OUT-PARAMETER-DELIVERY (rule 74l): by
                // name, since the result was stored through a slot no
                // out-parameter contract sanctions, not discarded.
                Some(place) => {
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line: node.line,
                        kind: LegacyDiagnosticKind::Unsupported {
                            description: crate::owned_out_formal::unsanctioned_owned_store(
                                called, place,
                            ),
                        },
                    });
                    for pointer in state.pointers.values_mut() {
                        pointer.unknown = true;
                        pointer.may_be_null = true;
                    }
                }
                None => {
                    // Card R130-CFL-ARENA-EXT (rule 111): an owned-unless
                    // call's selecting actual, read before the call.
                    let selecting = context.owned_unless.get(called).map(|parameter| {
                        arguments
                            .get(*parameter)
                            .and_then(Option::as_deref)
                            .and_then(|actual| state.pointers.get(actual))
                            .cloned()
                    });
                    context.record_applied_contract(called);
                    apply_contract_call(
                        function,
                        node.line,
                        called,
                        destination.as_deref(),
                        arguments,
                        contract,
                        produced_sites,
                        &mut state,
                        acquisition_lines,
                        &context.site_kinds,
                        &member_stated,
                        diagnostics,
                    );
                    if let Some(selecting) = selecting {
                        super::owned_unless::after_call(
                            &mut state,
                            called,
                            selecting.as_ref(),
                            produced_sites,
                        );
                    }
                    if let Some(adoptions) = context.helper_adoptions.get(called) {
                        super::helper_adoption::after_call(
                            function,
                            node.line,
                            called,
                            adoptions,
                            arguments,
                            produced_sites,
                            &mut state,
                            diagnostics,
                        );
                    }
                    // Rule 119 (card R135-3): if a `Derived(Borrowed)` callee
                    // took a member actual of a clean name-only derived base
                    // (e.g. `flb_input_name(input_chunk->in)`), bind its
                    // destination to that derived base.
                    if !context.derived_bases.is_empty()
                        && let Some(destination) = destination.as_deref()
                        && !is_indirect_place(destination)
                        && let ResourceReturnMode::Derived {
                            parameter,
                            extent: DerivedExtent::Borrowed,
                            nullable,
                            const_dropped,
                        } = contract.result
                        && state
                            .pointers
                            .get(destination)
                            .is_some_and(|ptr| ptr.targets.is_empty() && ptr.unknown)
                        && let Some(actual) = arguments.get(parameter).and_then(Option::as_deref)
                        && let Some(base) = super::derived_member_return::member_actual_derived_base(
                            &state,
                            &context.derived_bases,
                            actual,
                        )
                    {
                        let derived = derive_pointer(
                            Some(&base),
                            DerivedExtent::Borrowed,
                            nullable,
                            const_dropped,
                        );
                        state.pointers.insert(destination.to_owned(), derived);
                    }
                }
            }
            // Card W45-FB-RETRY-LIFETIME: the declared container effect, after
            // the call's borrowed reading.
            if let Some(operands) = container {
                container_publication::apply(
                    function,
                    node.line,
                    called,
                    operands,
                    &mut state,
                    diagnostics,
                );
            }
            // Card CALLEE-RETENTION-CLASS1 (rule 12t): the declared resets and
            // retentions, after the call's borrowed reading.
            if let Some(operands) = retention {
                retained_by_route::apply(
                    function,
                    node.line,
                    called,
                    operands,
                    destination.as_deref(),
                    &mut state,
                    diagnostics,
                );
                // Card CG22-CALLBACK-REGISTRY-CONTRACT (rules 13w, 13x): the
                // registry effects. Card OPENSSL-FREE-SESSION-REMOVE-INVOCATION
                // (C04.19 amended): before the keeps and drops, so a slot
                // invoked beside a drop reads the object before it. Before
                // that card no admitted declaration carried both, so the order
                // read nothing else.
                if let Some(callbacks) = &operands.callbacks {
                    callback_route::apply(
                        function,
                        node.line,
                        called,
                        callbacks,
                        destination.as_deref(),
                        &mut state,
                        acquisition_lines,
                        diagnostics,
                    );
                }
                // Card REFCOUNT-RESOURCE-KIND (rule 13b): the keeps and drops.
                if !operands.references.is_empty() {
                    reference_route::apply(
                        function,
                        node.line,
                        called,
                        &operands.references,
                        destination.as_deref(),
                        produced_sites,
                        acquisition_lines,
                        &mut state,
                        diagnostics,
                    );
                }
            }
            if !contract.interior_limited.is_empty() {
                for effect in &contract.interior_limited {
                    let Some(container) = arguments
                        .get(effect.parameter())
                        .and_then(|arg| arg.as_deref())
                        .and_then(|arg| arg.strip_prefix('&'))
                    else {
                        continue;
                    };
                    match effect {
                        qcore_schemas::contract::InteriorLimitedEffect::Init { member, .. } => {
                            apply_interior_init(
                                function,
                                node.line,
                                container,
                                member,
                                &mut state,
                                diagnostics,
                            );
                        }
                        qcore_schemas::contract::InteriorLimitedEffect::Owned {
                            member, ..
                        } => {
                            apply_interior_write(
                                function,
                                node.line,
                                container,
                                member,
                                &mut state,
                                diagnostics,
                            );
                        }
                        qcore_schemas::contract::InteriorLimitedEffect::Released {
                            member, ..
                        } => {
                            apply_interior_release(
                                function,
                                node.line,
                                container,
                                member,
                                &mut state,
                                diagnostics,
                            );
                        }
                    }
                }
            }
            if !contract.member_slot_outs.is_empty() {
                apply_member_slot_outs(
                    function,
                    node.line,
                    arguments,
                    &contract.member_slot_outs,
                    &mut state,
                    acquisition_lines,
                    diagnostics,
                );
            }
        }
        LegacyInstruction::OpaqueValue {
            destination,
            // Revalidated above, before the binding takes effect.
            alias_read: _,
        } => {
            state.pointers.insert(
                destination.clone(),
                AbstractPointer {
                    targets: BTreeSet::new(),
                    unknown: true,
                    may_be_null: true,
                    derivation: Derivation::Identity,
                },
            );
        }
        // Card VA-LOOP-AND-POINTER-ARG (rule 12c): a derived binding over no
        // base: owns nothing, refused at every custody position.
        LegacyInstruction::VaArgPointer { destination } => {
            state.pointers.insert(
                destination.clone(),
                derive_pointer(None, DerivedExtent::Exact, true, false),
            );
        }
        LegacyInstruction::ForgetScalar { destination } => {
            state.pointers.remove(destination);
        }
        LegacyInstruction::ScalarMemberStore { .. } => {}
        // Handled completely before this match: they return there.
        LegacyInstruction::IndirectScalarAccess { .. } | LegacyInstruction::PointerStep { .. } => {}
        // Card W44-INDIRECT-CALL-ARGUMENT-ACCESS: handled before this match too.
        LegacyInstruction::ArgumentReads { .. } => {}
        LegacyInstruction::AggregateStore { place } => {
            // The stored value carries no tracked identity, so the member binds
            // nothing. Whatever it previously linked is unlinked below, which
            // is what makes an overwritten resource visible as a residual.
            state.pointers.remove(place);
        }
        LegacyInstruction::BranchOnNull { .. }
        | LegacyInstruction::BranchOnValidity { .. }
        | LegacyInstruction::BranchOnResult { .. }
        | LegacyInstruction::BranchOnDistinct { .. } => {}
        // Card MK-EVENT-CELL-CROSS-FUNCTION (rule 38c).
        LegacyInstruction::CellProtocolStep { step } => {
            if super::descriptor_cells_route::apply_step(
                function,
                node.line,
                step,
                &mut state,
                diagnostics,
            ) {
                for host in step.hosts() {
                    context.record_applied_contract(host);
                }
            }
        }
        LegacyInstruction::Unknown {
            description,
            writes,
        } => {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line: node.line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: description.clone(),
                },
            });
            // CTWIN-RESIDUALS, shape `CTWIN-PUBLISH-INDIRECT`. The statement
            // keeps the refusal it already had — the attribution stays with the
            // gate that read it — and additionally withdraws the residual claim
            // on whatever identity it stored, because the destination is a
            // continued access on an object that outlives the call. Only the
            // sites the statement's own operands denote are marked, so an
            // unrelated resource's residual is untouched; a statement that
            // names no tracked identity marks nothing, and nothing here can
            // turn a refusal into an admission.
            //
            // The value test is the direct arm's, exactly: a source must denote
            // at least one site and must not be a declared scalar. Presence in
            // the binding map is *not* enough — an ordinary scalar assignment
            // puts a name there with no targets — and refusing on that would be
            // refusal without a property. Measured: `crc32c_table[k][n] = crc;`
            // in `librdkafka/crc32c.c` is the corpus's own witness, and it
            // publishes nothing.
            if let Some(publication) = context.publications.indirect.get(&node.line) {
                let published = publication
                    .sources
                    .iter()
                    .filter(|source| {
                        !context.publications.scalar_sources.contains(*source)
                            || carries_integer_identity(&state, source, &context.site_kinds)
                    })
                    .filter_map(|source| state.pointers.get(source))
                    .filter(|pointer| !pointer.targets.is_empty())
                    .cloned()
                    .collect::<Vec<_>>();
                if !published.is_empty() {
                    for pointer in &published {
                        mark_unresolved_effect(&mut state, pointer);
                    }
                    reject_publication(
                        function,
                        node.line,
                        &publication.place,
                        &mut state,
                        diagnostics,
                    );
                }
            }
            // Card AOM-BINDING-POISON. The refusal itself is unchanged — the
            // `Unsupported` diagnostic above still stands, still poisons the
            // path and still makes this function `Unknown` — and so is every
            // resource state: `state.resources` is not touched here and never
            // was. What is bounded is the collateral damage to *bindings*.
            //
            // `Unbounded` is the pre-repair behaviour and the answer for every
            // refusal that has no complete expression or statement text. A
            // `Sparing` refusal preserves only plain automatic names of this
            // body, never address-taken, that the refused text cannot write; see [`RefusedWrites`].
            // Rule 5l (7): a declared removal the refused text calls, read
            // from the bindings the statement ran in, and (card
            // UNCONTRACTED-CALL-CONTAINMENT-ACCUSATION) any tracked container
            // handed to an uncontracted call in the refused text.
            if let super::RefusedWrites::Removing {
                removals,
                uncontracted_owners,
                ..
            } = writes
            {
                for removal in removals {
                    refused_removal::apply(
                        &mut state,
                        removal.owner.as_deref(),
                        removal.item.as_deref(),
                    );
                }
                for owner in uncontracted_owners {
                    refused_removal::apply_uncontracted_owner(&mut state, owner);
                }
            }
            for (place, pointer) in state.pointers.iter_mut() {
                if writes.poisons(place) {
                    pointer.unknown = true;
                    pointer.may_be_null = true;
                }
            }
        }
        LegacyInstruction::NoOp => {}
        // Card W43-INDEXED-RESOURCE-COLLECTIONS: decided by [`transfer`]
        // before this function is reached; as a base instruction a counted
        // loop's header is a `NoOp` and its step a forget.
        LegacyInstruction::CountedLoopHeader { .. }
        | LegacyInstruction::CountedLoopEntry { .. } => {}
        LegacyInstruction::CountedLoopStep { index }
        | LegacyInstruction::DecrementLoopHeader { index, .. } => {
            state.pointers.remove(index);
        }
        LegacyInstruction::ElementStore { .. }
        | LegacyInstruction::ElementRelease { .. }
        | LegacyInstruction::BranchOnElementNull { .. } => {
            unreachable!("element operations are transferred by `transfer`")
        }
        // Card W45-SUB-OBJECT-STORES: decided by [`transfer`].
        LegacyInstruction::SubObjectStore { .. } => {
            unreachable!("sub-object stores are transferred by `transfer`")
        }
        // Card CG11-POINTER-VALUED-STORES: decided by [`transfer`].
        LegacyInstruction::PointerStore { .. } => {
            unreachable!("pointer stores are transferred by `transfer`")
        }
        // Card OUT-SLOT-MEMBER-THEN-FRESH: decided by [`transfer_dispatch`].
        LegacyInstruction::MoveOut { .. } => {
            unreachable!("move-outs are transferred by `transfer_dispatch`")
        }
        LegacyInstruction::InteriorMoveOut {
            container,
            member,
            destination,
            site,
        } => {
            let key = (container.clone(), member.clone());
            match state.interior_limited.get(&key).copied() {
                Some(InteriorState::Inactive | InteriorState::Live { .. }) => {
                    state
                        .interior_limited
                        .insert(key.clone(), InteriorState::MovedOut);
                    state.moved_out_dest.insert(key, destination.clone());
                    if is_indirect_place(destination)
                        && !context.sanctioned.contains(destination.as_str())
                    {
                        reject_unsanctioned_store(
                            function,
                            node.line,
                            destination,
                            &mut state,
                            diagnostics,
                        );
                    } else {
                        widened_out_slot::record_co_live(&mut state, *site);
                        state.resources.insert(*site, LIVE);
                        state.pointers.insert(
                            destination.clone(),
                            AbstractPointer {
                                targets: BTreeSet::from([*site]),
                                unknown: false,
                                may_be_null: true,
                                derivation: Derivation::Identity,
                            },
                        );
                    }
                }
                Some(InteriorState::MovedOut | InteriorState::Fault) => {
                    state.interior_limited.insert(key, InteriorState::Fault);
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line: node.line,
                        kind: LegacyDiagnosticKind::UseAfterRelease {
                            acquisition_line: node.line,
                        },
                    });
                }
                None => {
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line: node.line,
                        kind: LegacyDiagnosticKind::Unsupported {
                            description: format!(
                                "frame-interior move-out of untracked `{container}.{member}`"
                            ),
                        },
                    });
                    state.unmodeled = true;
                }
            }
        }
        LegacyInstruction::SelfInitCall { .. } | LegacyInstruction::TrackedSelfInit { .. } => {
            unreachable!("checked initializer calls are transferred by dispatch")
        }
    }
    // If a moved-out frame-interior destination (e.g. `*out_buf` from
    // `*out_buf = tmp_sbuf.data;`) is overwritten by a later statement (e.g.
    // `*out_buf = dec_out_buf;`) or passed to a refused call (e.g.
    // `merge_record_and_extra_keys(..., out_buf, ...)`), retract the
    // `MovedOut` accusation into `unresolved_interior` so a subsequent
    // `msgpack_sbuffer_destroy(&tmp_sbuf)` stays fail-closed `Unknown`
    // rather than falsely accusing `DoubleRelease`.
    if !state.moved_out_dest.is_empty()
        && !matches!(node.instruction, LegacyInstruction::InteriorMoveOut { .. })
    {
        let overwritten_dest: Option<&str> = match &node.instruction {
            LegacyInstruction::Alias { destination, .. }
            | LegacyInstruction::Acquire { destination, .. }
            | LegacyInstruction::Clear { destination }
            | LegacyInstruction::OpaqueValue { destination, .. } => Some(destination.as_str()),
            LegacyInstruction::ContractCall { destination, .. } => destination.as_deref(),
            _ => None,
        };
        let refused_line_reads = if matches!(node.instruction, LegacyInstruction::Unknown { .. }) {
            context.publications.line_reads.get(&node.line)
        } else {
            None
        };
        let retracted: Vec<(String, String)> = state
            .moved_out_dest
            .iter()
            .filter_map(|(key, dest)| {
                let base = dest.strip_prefix('*').unwrap_or(dest.as_str());
                let touched = overwritten_dest == Some(dest.as_str())
                    || refused_line_reads.is_some_and(|lr| {
                        lr.statement.contains_key(base) || lr.condition.contains_key(base)
                    });
                touched.then(|| key.clone())
            })
            .collect();
        for key in retracted {
            state.retracted_interior.insert(key);
        }
    }
    // O04-B09B10: a custody-taking member read handed the linked child to the
    // callee, whose contract effect above released or consumed it. The member
    // now holds a value this projection must not denote again, so drop both the
    // place binding and the field link. A second read of the same member then
    // fails `bound_read_resolves` — conjunct 2 for the binding, conjunct 3 for
    // the link — instead of releasing the same identity twice, and an escape of
    // the aggregate no longer cascades to a child it no longer holds.
    if let LegacyInstruction::ContractCall {
        aggregate_consumed, ..
    } = &node.instruction
    {
        for place in aggregate_consumed {
            state.pointers.remove(place);
            let (Some(owner), Some(field)) = (
                crate::aggregate_store::place_owner(place),
                crate::aggregate_store::place_field(place),
            ) else {
                continue;
            };
            let Some(owner_site) = resolved_aggregate_owner(&state, owner, &context.caller_sites)
            else {
                continue;
            };
            if let Some(fields) = state.field_links.get_mut(&owner_site) {
                fields.remove(field);
                if fields.is_empty() {
                    state.field_links.remove(&owner_site);
                }
            }
        }
    }
    if let Some((owner_site, field, place)) = stored_field {
        // Card W43-LIBC-RESULT-ALIAS: a derived pointer stored into a member
        // would link the *base* under the aggregate, so escaping the aggregate
        // would cascade to an object the member does not own. Refuse the link.
        if let Some(pointer) = state
            .pointers
            .get(&place)
            .filter(|pointer| !pointer.derivation.is_identity())
            .cloned()
        {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line: node.line,
                kind: LegacyDiagnosticKind::UnknownAlias {
                    variable: place.clone(),
                },
            });
            mark_unresolved_effect(&mut state, &pointer);
            state.pointers.remove(&place);
            if let Some(fields) = state.field_links.get_mut(&owner_site) {
                fields.remove(&field);
                if fields.is_empty() {
                    state.field_links.remove(&owner_site);
                }
            }
            return state;
        }
        let children = state
            .pointers
            .get(&place)
            .map(|pointer| pointer.targets.clone())
            .unwrap_or_default();
        let entry = state.field_links.entry(owner_site).or_default();
        if children.is_empty() {
            entry.remove(&field);
        } else {
            entry.insert(field.clone(), children);
        }
        if entry.is_empty() {
            state.field_links.remove(&owner_site);
        }
        // Card B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED: the store holds here.
        field_link_join_route::stored(&mut state, owner_site, &field);
    }
    state
}

/// The admitted aggregate field place an instruction stores into, if any.
pub(super) fn written_field_place(instruction: &LegacyInstruction) -> Option<&str> {
    let place = match instruction {
        LegacyInstruction::AggregateStore { place } => place.as_str(),
        LegacyInstruction::Alias { destination, .. } | LegacyInstruction::Clear { destination } => {
            destination.as_str()
        }
        LegacyInstruction::ContractCall { destination, .. } => destination.as_deref()?,
        _ => return None,
    };
    crate::aggregate_store::is_field_place(place).then_some(place)
}

/// Whether an admitted bound read of `place` denotes, here and now, exactly the
/// identity an admitted store linked into that member (card O04-READ-BOUND).
///
/// Three conjuncts, all flow-sensitive and all fail-closed:
///
/// 1. the **owner** resolves through [`resolved_aggregate_owner`] — one live
///    identity this body acquired, never a caller-held, nullable or
///    unresolved-effect one. A read through a released or escaped aggregate can
///    therefore never be admitted, which is card C00's lesson in this direction;
/// 2. the **place** is bound to a definite, non-empty target set. A member this
///    body never stored into carries no identity to denote;
/// 3. the place's targets are **exactly** the field link the store recorded
///    under that owner. A binding that has drifted from its link — through a
///    path join, a refutation or any other route — is refused rather than
///    believed;
/// 4. every linked identity is itself **live** and carries no unresolved
///    effect. A member left pointing at an identity this body already released
///    or published is a dangling read, and admitting it is exactly the mistake
///    card C00 records: the whole point of premise 4 is that a read through a
///    released pointer must never reach `Safe`.
pub(super) fn bound_read_resolves(
    state: &AbstractState,
    place: &str,
    caller_sites: &BTreeSet<usize>,
) -> bool {
    let (Some(owner), Some(field)) = (
        crate::aggregate_store::place_owner(place),
        crate::aggregate_store::place_field(place),
    ) else {
        return false;
    };
    let Some(owner_site) = resolved_aggregate_owner(state, owner, caller_sites) else {
        return false;
    };
    let Some(pointer) = state.pointers.get(place) else {
        return false;
    };
    if pointer.unknown || pointer.targets.is_empty() || !pointer.derivation.is_identity() {
        return false;
    }
    if state
        .field_links
        .get(&owner_site)
        .and_then(|fields| fields.get(field))
        != Some(&pointer.targets)
    {
        return false;
    }
    // Card B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED: a link that may not hold
    // on every path denotes no identity on every path.
    if field_link_join_route::partial_field(state, owner_site, field) {
        return false;
    }
    pointer.targets.iter().all(|site| {
        state.resources.get(site) == Some(&LIVE) && !state.unresolved_effect_sites.contains(site)
    })
}

/// The single live identity an admitted aggregate base denotes here, when the
/// projection can name exactly one and this body acquired it.
/// Card **W45-FB-BACKLOG-CUSTODY** (rule 5l (5)): the places a contracted call
/// refused before its effects hands on — what its contract says it may move:
/// the actuals at custody positions, the entries of its container effects and
/// the bound reads it takes. A `Borrowed` actual the contract moves nothing
/// through is not handed on. Any other instruction hands on nothing here.
pub(super) fn refused_call_hand_ons(instruction: &LegacyInstruction) -> Vec<&str> {
    let LegacyInstruction::ContractCall {
        arguments,
        contract,
        aggregate_consumed,
        container,
        ..
    } = instruction
    else {
        return Vec::new();
    };
    contract
        .parameters
        .iter()
        .zip(arguments)
        .filter(|(mode, _)| !matches!(mode, ResourceParameterMode::Borrowed))
        .filter_map(|(_, argument)| argument.as_deref())
        .chain(
            container
                .iter()
                .flat_map(|operands| operands.0.iter())
                .filter_map(|operand| match operand {
                    container_publication::Operand::Published {
                        entry: container_publication::Entry::Name(name),
                        ..
                    }
                    | container_publication::Operand::Unpublished {
                        entry: container_publication::Entry::Name(name),
                        ..
                    } => Some(name.as_str()),
                    _ => None,
                }),
        )
        .chain(aggregate_consumed.iter().map(String::as_str))
        .collect()
}

/// Card **CURRENT-CONTEXT-NEW-TRIAGE** (rule 5l (6)): the places a B08 field
/// store refused on its owner hands on. An `Alias` store hands on its value; a
/// contracted call whose result the store would take is refused before its
/// effects, so it hands on what [`refused_call_hand_ons`] lists. A null store
/// (`Clear`) and an identity-free `AggregateStore` hand on nothing.
pub(super) fn refused_store_hand_ons(instruction: &LegacyInstruction) -> Vec<&str> {
    match instruction {
        LegacyInstruction::Alias { source, .. } => vec![source.as_str()],
        LegacyInstruction::ContractCall { .. } => refused_call_hand_ons(instruction),
        _ => Vec::new(),
    }
}

pub(super) fn resolved_aggregate_owner(
    state: &AbstractState,
    owner: &str,
    caller_sites: &BTreeSet<usize>,
) -> Option<usize> {
    let pointer = state.pointers.get(owner)?;
    // Card W43-LIBC-RESULT-ALIAS: a derived pointer is not the aggregate's own
    // identity, so it resolves no owner.
    if pointer.unknown
        || pointer.may_be_null
        || pointer.targets.len() != 1
        || !pointer.derivation.is_identity()
    {
        return None;
    }
    let site = pointer.targets.first().copied()?;
    if caller_sites.contains(&site)
        || state.nullable_sites.contains(&site)
        || state.unresolved_effect_sites.contains(&site)
    {
        return None;
    }
    (state.resources.get(&site) == Some(&LIVE)).then_some(site)
}

/// Card **W43-RESULT-ALIAS-CONST-WRITE**: whether `base` is bound to a derived
/// pointer whose derivation chain dropped `const`. Writing through such a
/// pointer may modify read-only/`const` storage (C11 6.7.3p6) and must be
/// refused fail-closed (`Unknown`, never `Safe`).
pub(super) fn base_is_const_dropped(state: &AbstractState, base: &str) -> bool {
    state
        .pointers
        .get(base)
        .is_some_and(|pointer| pointer.derivation.is_const_dropped())
}

/// Whether a scalar member-store base denotes one identity that is safe to
/// dereference at this point.  Caller provenance is immaterial: unlike an
/// aggregate link store, this instruction neither creates nor transfers an
/// identity.  Nullability, ambiguity, release/escape and unresolved effects
/// all refuse.
pub(super) fn scalar_member_store_base_resolves(state: &AbstractState, base: &str) -> bool {
    let Some(pointer) = state.pointers.get(base) else {
        return false;
    };
    // Card SLOT-MOVE-AND-INTERIOR-BORROW (rule 12y): a store through a
    // non-null borrow is a write to its parent, admitted where the parent is
    // the caller's object (no target) or one live identity.
    // Card W43-RESULT-ALIAS-CONST-WRITE: refuse when `const_dropped` is true.
    if matches!(
        pointer.derivation,
        Derivation::Derived {
            extent: DerivedExtent::Borrowed,
            const_dropped: false,
            ..
        }
    ) && !pointer.may_be_null
    {
        return match pointer.targets.iter().copied().collect::<Vec<_>>()[..] {
            [] => pointer.unknown,
            [site] => {
                !pointer.unknown
                    && !state.nullable_sites.contains(&site)
                    && !state.unresolved_effect_sites.contains(&site)
                    && state.resources.get(&site) == Some(&LIVE)
            }
            _ => false,
        };
    }
    // Card W43-LIBC-RESULT-ALIAS: nor is a derived pointer a store base.
    if pointer.unknown
        || pointer.may_be_null
        || pointer.targets.len() != 1
        || !pointer.derivation.is_identity()
    {
        return false;
    }
    let Some(site) = pointer.targets.first() else {
        return false;
    };
    !state.nullable_sites.contains(site)
        && !state.unresolved_effect_sites.contains(site)
        && state.resources.get(site) == Some(&LIVE)
}

/// Card **W43-INDIRECT-ACCESS-GENERAL**: whether a typed scalar access may
/// dereference `base` at this point. Exactly three bindings are admitted:
///
/// 1. **no binding on any reaching path.** No modeled statement ever bound the
///    name, so the object it designates is none this projection tracks: a
///    formal's caller-provided pointer, an automatic array, or a name whose only
///    binding statement was itself refused, which already keeps the function
///    `Unknown`. Its nullness and extent are outside the property, exactly as
///    they are for an unbound name at a `Borrowed` position;
/// 2. **a non-null binding with no tracked target**: an untracked or
///    derived-untracked pointer after its null test, or an opaque member value
///    after its null test. The only other way to lose every target, widening,
///    is itself refused wherever it happens;
/// 3. **exactly one known, non-null, live identity** with neither a nullable
///    nor an unresolved-effect marker, identity or derived alike: a derived
///    pointer dereferences its base's allocation.
///
/// A possibly-null binding (it must be guarded), a mixed derivation, an
/// ambiguous, released, escaped or unresolved identity, and an unknown binding
/// that still carries a tracked target all refuse.
pub(super) fn indirect_scalar_base_resolves(state: &AbstractState, base: &str) -> bool {
    let Some(pointer) = state.pointers.get(base) else {
        return true;
    };
    if pointer.may_be_null || matches!(pointer.derivation, Derivation::Mixed) {
        return false;
    }
    if pointer.targets.is_empty() {
        return pointer.unknown;
    }
    if pointer.unknown || pointer.targets.len() != 1 {
        return false;
    }
    let Some(site) = pointer.targets.first() else {
        return false;
    };
    !state.nullable_sites.contains(site)
        && !state.unresolved_effect_sites.contains(site)
        && state.resources.get(site) == Some(&LIVE)
}

/// Card **W44-INDIRECT-CHAIN-ACCESS**: the read-only view of one state the
/// chain obligation decides on. It reads bindings, statuses, markers and field
/// links and changes nothing.
impl crate::indirect_chain_access::ChainView for AbstractState {
    fn binding(&self, place: &str) -> Option<crate::indirect_chain_access::LinkBinding<'_>> {
        self.pointers
            .get(place)
            .map(|pointer| crate::indirect_chain_access::LinkBinding {
                targets: &pointer.targets,
                unknown: pointer.unknown,
                may_be_null: pointer.may_be_null,
                identity: pointer.derivation.is_identity(),
            })
    }

    fn exactly_live(&self, site: usize) -> bool {
        !self.nullable_sites.contains(&site)
            && !self.unresolved_effect_sites.contains(&site)
            && self.resources.get(&site) == Some(&LIVE)
    }

    // Card CG10-BOUND-UNTRACKED-ROOTS (rule 11d): the per-path premise, read
    // off this state (`legacy_bound_untracked.rs`).
    fn bound_untracked(&self, root: &str) -> bool {
        bound_untracked_route::premise(self, root, true) == crate::bound_untracked::Premise::Holds
    }

    fn member_may_be_null(&self, place: &str) -> bool {
        self.null_member_places.contains(place)
    }

    fn field_link(&self, owner: usize, field: &str) -> Option<&BTreeSet<usize>> {
        // Card B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED: a link that may not
        // hold on every path is a link that equals no binding, so the chain
        // refuses at it rather than reading it as untracked.
        static NO_CHILD: BTreeSet<usize> = BTreeSet::new();
        if field_link_join_route::partial_field(self, owner, field) {
            return Some(&NO_CHILD);
        }
        self.field_links.get(&owner)?.get(field)
    }
}

/// Refuse a `return` of a pointer whose single resolved identity was already
/// consumed by a callee (`status == ESCAPED`, not published, not forget-marked
/// by `ElementsReleased`), so insert-and-return-borrowed-handle helpers (such
/// as `cmt_otlp_metadata.c::legacy_child`) refuse fail-closed (`Unknown`)
/// instead of accusing `CustodyConflict` (`Unsafe`).
fn refuse_return_of_consumed(
    function: &str,
    line: usize,
    source: &str,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> bool {
    let Some(pointer) = state.pointers.get(source).cloned() else {
        return false;
    };
    let resolved =
        !pointer.unknown && pointer.targets.len() == 1 && pointer.derivation.is_identity();
    if !resolved {
        return false;
    }
    let site = *pointer.targets.first().expect("one target");
    let status = state.resources.get(&site).copied().unwrap_or(0);
    if status != ESCAPED
        || state.published.contains(&site)
        || state.forget_marked.contains_key(&site)
    {
        return false;
    }
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::Unsupported {
            description: format!(
                "return of `{source}`, which a callee already consumed; non-owning return is unmodeled"
            ),
        },
    });
    mark_unresolved_effect(state, &pointer);
    state.unmodeled = true;
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_resource_action(
    function: &str,
    line: usize,
    source: &str,
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
    escape: bool,
    nullable: bool,
) {
    if escape {
        return resource_action(
            function,
            line,
            source,
            state,
            acquisition_lines,
            diagnostics,
            escape,
            nullable,
        );
    }
    // Card NULLABLE-GUARDED-RELEASE (rule 74c): what a refused release marks.
    let marked = state.unresolved_effect_sites.clone();
    let reported = diagnostics.clone();
    let targets = state
        .pointers
        .get(source)
        .map(|pointer| pointer.targets.clone());
    let pointer_unknown = state
        .pointers
        .get(source)
        .is_none_or(|pointer| pointer.unknown);
    resource_action(
        function,
        line,
        source,
        state,
        acquisition_lines,
        diagnostics,
        escape,
        nullable,
    );
    let has_new_unknown_alias = diagnostics
        .difference(&reported)
        .any(|d| matches!(d.kind, LegacyDiagnosticKind::UnknownAlias { .. }));
    if has_new_unknown_alias && line > 0 {
        state.release_unknown_alias_lines.insert(line);
        if escape {
            state.transfer_unknown_alias_lines.insert(line);
        }
    }
    settled_leak_route::record_refused_release(
        state,
        &marked,
        targets.as_ref(),
        pointer_unknown,
        diagnostics.difference(&reported),
    );
}

#[allow(clippy::too_many_arguments)]
fn resource_action(
    function: &str,
    line: usize,
    source: &str,
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
    escape: bool,
    nullable: bool,
) {
    let pointer = state
        .pointers
        .get(source)
        .cloned()
        .unwrap_or(AbstractPointer {
            targets: BTreeSet::new(),
            unknown: true,
            may_be_null: true,
            derivation: Derivation::Identity,
        });
    // Card W43-LIBC-RESULT-ALIAS: never release, escape or consume a base
    // through a pointer derived from it.
    if !pointer.derivation.is_identity() {
        let mode = if escape {
            ResourceParameterMode::Consumed { nullable }
        } else {
            ResourceParameterMode::Released { nullable }
        };
        derived_custody_refusal(function, line, source, &pointer, mode, state, diagnostics);
        return;
    }
    let unresolved = pointer.unknown
        || pointer.targets.len() > 1
        || (!nullable && (pointer.targets.is_empty() || pointer.may_be_null));
    if unresolved {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: source.to_owned(),
            },
        });
    }
    let unresolved_nullability = !nullable
        && pointer
            .targets
            .iter()
            .any(|site| state.nullable_sites.contains(site));
    if unresolved_nullability {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: format!("nullable resource `{source}` used by a non-null contract"),
            },
        });
    }
    if unresolved || unresolved_nullability {
        // One source action cannot discharge every possible selected target.
        // Preserve the residual obligations when target identity is unknown.
        mark_unresolved_effect(state, &pointer);
        return;
    }
    if !cascade_is_unambiguous(state, &pointer.targets) {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: source.to_owned(),
            },
        });
        mark_unresolved_effect(state, &pointer);
        return;
    }
    for site in pointer.targets.clone() {
        // Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`):
        // releasing or consuming a site while its conditional-release return
        // code is still untested must fail closed (`Unknown`), never discharge
        // optimistically.
        if state
            .pending_conditional_releases
            .iter()
            .any(|pending| pending.param_site == site)
        {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: format!(
                        "conditional-release-result-untested: resource `{source}` used while conditional release return code is still untested"
                    ),
                },
            });
            let pending_ptr = AbstractPointer {
                targets: BTreeSet::from([site]),
                ..AbstractPointer::default()
            };
            mark_unresolved_effect(state, &pending_ptr);
            state.unmodeled = true;
            continue;
        }
        let status = state.resources.get(&site).copied().unwrap_or(0);
        // Cards LOOP-NULL-STORE-AFTER-RELEASE and LOOP-NULL-STORE-ESCAPE: a
        // null-accepting release or consumption through a maybe-null binding
        // that no `RELEASED`/`ESCAPED` path binds to `site` is a no-op on
        // those paths, so it reads the status without that terminal bit.
        let status = released_binding_route::release_status(
            state, source, &pointer, site, status, nullable, escape,
        );
        // Card W45-FB-RETRY-LIFETIME: a published object belongs to its
        // container; transferring it again is refused, not accused. A release
        // of it keeps the `release_after_escape` report below.
        if escape
            && container_publication::refuse_escape_of_published(
                function,
                line,
                source,
                site,
                state,
                diagnostics,
            )
        {
            let published = AbstractPointer {
                targets: BTreeSet::from([site]),
                ..AbstractPointer::default()
            };
            mark_unresolved_effect(state, &published);
            state.unmodeled = true;
            continue;
        }
        // Card CALLEE-RETENTION-CLASS1 (rule 12t): a pointer a live holder
        // retains is neither released nor handed on; the refusal is a hazard,
        // never an accusation.
        if retained_by_route::refuse_release_of_held(
            function,
            line,
            source,
            site,
            state,
            diagnostics,
        ) || super::descriptor_cells_route::refuse_release_of_holder(
            function,
            line,
            source,
            site,
            state,
            diagnostics,
        ) {
            let held = AbstractPointer {
                targets: BTreeSet::from([site]),
                ..AbstractPointer::default()
            };
            mark_unresolved_effect(state, &held);
            state.unmodeled = true;
            continue;
        }
        // Card FB-TEARDOWN-DESTROY-DECLARATIONS (rule 30 at a direct call):
        // an object a call took through a path it left stale is not the
        // caller's to release or hand on again; the refusal is a hazard,
        // never an accusation.
        if member_path_route::refuse_release_of_taken(
            function,
            line,
            source,
            site,
            state,
            diagnostics,
        ) {
            let held = AbstractPointer {
                targets: BTreeSet::from([site]),
                ..AbstractPointer::default()
            };
            mark_unresolved_effect(state, &held);
            state.unmodeled = true;
            continue;
        }
        // Card CG22-CALLBACK-REGISTRY-CONTRACT (rule 13x): a holder whose
        // registry owns elements is released only through the registry.
        if !escape
            && callback_route::refuse_release_of_registry(
                function,
                line,
                source,
                site,
                state,
                diagnostics,
            )
        {
            let held = AbstractPointer {
                targets: BTreeSet::from([site]),
                ..AbstractPointer::default()
            };
            mark_unresolved_effect(state, &held);
            state.unmodeled = true;
            continue;
        }
        if escape && status != LIVE {
            if status & RELEASED == 0
                && status & CONTAINED == 0
                && !state.forget_marked.contains_key(&site)
                && (state.unresolved_effect_sites.contains(&site)
                    || state.published_may.contains(&site))
            {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "transfer of `{source}`, whose custody is unresolved after a refused or publishing operation"
                        ),
                    },
                });
                let withdrawn = AbstractPointer {
                    targets: BTreeSet::from([site]),
                    ..AbstractPointer::default()
                };
                mark_unresolved_effect(state, &withdrawn);
                state.unmodeled = true;
                continue;
            }
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::CustodyConflict {
                    acquisition_line: acquisition_line(acquisition_lines, site),
                },
            });
            continue;
        }
        if status & CONTAINED != 0 {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::CustodyConflict {
                    acquisition_line: acquisition_line(acquisition_lines, site),
                },
            });
        }
        if escape {
            state
                .resources
                .insert(site, (status & !(LIVE | CONTAINED)) | ESCAPED);
        } else {
            if status & RELEASED != 0 {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::DoubleRelease {
                        acquisition_line: acquisition_line(acquisition_lines, site),
                    },
                });
            }
            if status & ESCAPED != 0 {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::ReleaseAfterEscape {
                        acquisition_line: acquisition_line(acquisition_lines, site),
                    },
                });
            }
            state
                .resources
                .insert(site, (status & !(LIVE | CONTAINED)) | RELEASED);
            // Card UNRESOLVED-SITE-USE-AFTER-RELEASE-UNDECIDED: a direct
            // release of a settled identity that already carried an unresolved
            // mark ended the object itself (not an owner's cascade), so a
            // later scalar access through that identity is a validated
            // `UseAfterRelease`.
            if state.unresolved_effect_sites.contains(&site) {
                state.directly_released_unresolved_sites.insert(site);
            }
            // Card CALLEE-RETENTION-CLASS1 (rule 12t): a released holder
            // holds nothing any more.
            retained_by_route::holder_released(state, site);
        }
        // Card B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED: the escape census, and
        // the refusal of an escape that does not carry a possibly-live child
        // on every path.
        if escape {
            field_link_join_route::record_escape_exposure(function, line, state, site);
            // Card CUSTODY-BREAKAGE-HELPER-ADOPTION: an escaping aggregate whose
            // field link still points to a released identity would publish a
            // dangling member; refuse fail-closed rather than reporting Safe.
            if let Some(fields) = state.field_links.get(&site) {
                for (field, children) in fields {
                    if children.iter().any(|child| {
                        state
                            .resources
                            .get(child)
                            .is_some_and(|&status| status & RELEASED != 0)
                    }) {
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::Unsupported {
                                description: format!(
                                    "escaping `{source}` holds dangling field link `{field}` to a released identity"
                                ),
                            },
                        });
                    }
                }
            }
        }
        let refused = cascade_resource_action(state, site, escape);
        field_link_join_route::report_escape_refusal(function, line, &refused, diagnostics);
    }
}

pub(super) fn mark_unresolved_effect(state: &mut AbstractState, pointer: &AbstractPointer) {
    let mut pending = if pointer.unknown {
        state.resources.keys().copied().collect::<BTreeSet<_>>()
    } else {
        pointer.targets.clone()
    };
    let mut visited = BTreeSet::new();
    while let Some(site) = pending.pop_first() {
        if visited.insert(site) {
            state.unresolved_effect_sites.insert(site);
            if let Some(children) = state.contained.get(&site) {
                pending.extend(children);
            }
            if let Some(fields) = state.field_links.get(&site) {
                pending.extend(fields.values().flatten().copied());
            }
        }
    }
}

pub(super) fn cascade_is_unambiguous(state: &AbstractState, roots: &BTreeSet<usize>) -> bool {
    let mut pending = roots.clone();
    let mut visited = BTreeSet::new();
    while let Some(owner) = pending.pop_first() {
        if !visited.insert(owner) {
            return false;
        }
        for child in state.contained.get(&owner).into_iter().flatten() {
            if state.resources.get(child) != Some(&CONTAINED)
                || state
                    .contained
                    .iter()
                    .any(|(other, children)| *other != owner && children.contains(child))
            {
                return false;
            }
            pending.insert(*child);
        }
    }
    true
}

/// Returns the linked children an escape refused (card
/// B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED); the caller reports them.
pub(super) fn cascade_resource_action(
    state: &mut AbstractState,
    owner: usize,
    escape: bool,
) -> BTreeSet<usize> {
    let mut pending = state.contained.remove(&owner).unwrap_or_default();
    let mut visited = BTreeSet::new();
    while let Some(site) = pending.pop_first() {
        if !visited.insert(site) {
            continue;
        }
        if let Some(children) = state.contained.remove(&site) {
            pending.extend(children);
        }
        let status = state.resources.get(&site).copied().unwrap_or(0);
        let terminal = if escape { ESCAPED } else { RELEASED };
        state
            .resources
            .insert(site, (status & !(LIVE | CONTAINED)) | terminal);
    }
    if escape {
        cascade_field_links_on_escape(state, owner)
    } else {
        BTreeSet::new()
    }
}

/// B08: publishing an aggregate publishes the resources its admitted members
/// link, so a live linked child escapes with its owner rather than being
/// reported as a leak. A child in any other state is left exactly as it is and
/// recorded as an unresolved effect: a member still pointing at a released
/// identity when its aggregate escapes is a hazard this projection will not
/// decide in either direction.
///
/// Card **B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED** (rule 11c): a child that
/// may be live and is not linked on every path, or whose status is mixed, is
/// not escaped; it keeps its status with an unresolved effect and is
/// returned, so the caller reports the refusal. Before the card such a child
/// was escaped, or left unresolved, silently. See
/// [`field_link_join_route::escape_cascade`].
///
/// **Releasing** an owner deliberately does not reach this function
/// (premise P-B08-SHALLOW): a declared `resource_released` release names one
/// identity, and a plain C field store carries no declared destructor
/// obligation, so a child still live there stays live and is reported.
pub(super) fn cascade_field_links_on_escape(
    state: &mut AbstractState,
    owner: usize,
) -> BTreeSet<usize> {
    field_link_join_route::escape_cascade(state, owner)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_contract_call(
    function: &str,
    line: usize,
    called: &str,
    destination: Option<&str>,
    arguments: &[Option<String>],
    contract: &ResourceFunctionContract,
    produced_sites: &[usize],
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    kinds: &BTreeMap<usize, ResourceKind>,
    member_stated: &BTreeSet<String>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    // A restored result needs exact membership before any parameter effect.
    // Snapshot its binding now, including when the destination aliases an actual.
    let restored = if let ResourceReturnMode::Removed {
        parameter,
        nullable,
    } = contract.result
    {
        match super::detach_route::prepare(
            function,
            line,
            called,
            arguments,
            contract,
            parameter,
            nullable,
            state,
            diagnostics,
        ) {
            Some(pointer) => Some(pointer),
            None => return,
        }
    } else {
        None
    };
    // Card W43-LIBC-RESULT-ALIAS: a derived pointer owns nothing, so no
    // custody-bearing parameter effect is ever applied through one. Each such
    // position is skipped below; the one accusable shape (an interior pointer
    // handed to a release) is reported from the settled states by
    // `report_derived_pointer_violations`, and every other one refuses here.
    let mut derived_positions = BTreeSet::new();
    for (index, mode) in contract.parameters.iter().copied().enumerate() {
        if matches!(
            mode,
            ResourceParameterMode::Borrowed | ResourceParameterMode::Out { .. }
        ) {
            continue;
        }
        let Some(source) = arguments.get(index).and_then(Option::as_deref) else {
            continue;
        };
        let Some(pointer) = state.pointers.get(source).cloned() else {
            continue;
        };
        if pointer.derivation.is_identity() {
            continue;
        }
        derived_positions.insert(index);
        derived_custody_refusal(function, line, source, &pointer, mode, state, diagnostics);
    }
    if let ResourceReturnMode::Reallocated { parameter, .. } = contract.result
        && derived_positions.contains(&parameter)
    {
        return;
    }
    // Reallocation consumes at most one proven live original on success.
    // A null old value carries no custody only when its input contract permits it.
    // Validate it before any other parameter effect or result allocation.
    if let ResourceReturnMode::Reallocated { parameter, .. } = contract.result {
        let input_nullable = matches!(
            contract.parameters.get(parameter),
            Some(ResourceParameterMode::Owned { nullable: true })
        );
        let source = arguments.get(parameter).and_then(Option::as_deref);
        let old = source
            .and_then(|source| state.pointers.get(source))
            .cloned();
        let valid = old.as_ref().is_some_and(|old| {
            !old.unknown
                && old.targets.len() <= 1
                // Card W43-DESCRIPTOR-RESOURCE-TRACKING: a replacement relation
                // is specified for the declared kind only.
                && old
                    .targets
                    .iter()
                    .all(|site| kind_of(kinds, *site) == contract.parameter_kind(parameter))
                && (input_nullable || (old.targets.len() == 1 && !old.may_be_null))
                && old.targets.iter().all(|site| {
                    state.resources.get(site) == Some(&LIVE)
                        && (input_nullable || !state.nullable_sites.contains(site))
                        && !state.unresolved_effect_sites.contains(site)
                })
        });
        if !valid {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::UnknownAlias {
                    variable: source.unwrap_or(called).to_owned(),
                },
            });
            mark_unresolved_effect(
                state,
                &old.unwrap_or(AbstractPointer {
                    unknown: true,
                    ..Default::default()
                }),
            );
            return;
        }
    }
    let mut sites = produced_sites.iter().copied();
    // Apply input custody effects before assigning a return value. This is
    // essential when the destination aliases a consumed/reallocated argument.
    for (index, mode) in contract.parameters.iter().copied().enumerate() {
        let source = arguments.get(index).and_then(Option::as_deref);
        if matches!(contract.result, ResourceReturnMode::Removed { parameter, .. } if parameter == index)
            && restored
                .as_ref()
                .is_some_and(|pointer| pointer.targets.is_empty())
        {
            // Checked null item: no removal, no ownership transfer.
            continue;
        }
        if derived_positions.contains(&index) {
            continue;
        }
        // Card W43-DESCRIPTOR-RESOURCE-TRACKING: a custody-bearing position
        // touches only an obligation of its own kind. A release of another
        // kind discharges nothing and is accused from the settled states; any
        // other mismatched custody position refuses.
        if !matches!(
            mode,
            ResourceParameterMode::Borrowed | ResourceParameterMode::Out { .. }
        ) && let Some(source) = source
            && kind_mismatch(state, source, contract.parameter_kind(index), kinds)
        {
            refuse_kind_mismatch(function, line, source, mode, state, diagnostics);
            continue;
        }
        // An aggregate owner that is itself a derived pointer relates the child
        // to an object the owner does not own.
        if let ResourceParameterMode::Stored {
            owner_parameter, ..
        }
        | ResourceParameterMode::Removed {
            owner_parameter, ..
        } = mode
            && derived_positions.contains(&owner_parameter)
        {
            if let Some(source) = source {
                let child = state
                    .pointers
                    .get(source)
                    .cloned()
                    .unwrap_or(AbstractPointer {
                        unknown: true,
                        ..AbstractPointer::default()
                    });
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: source.to_owned(),
                    },
                });
                mark_unresolved_effect(state, &child);
            }
            if matches!(mode, ResourceParameterMode::Removed { .. }) {
                refused_removal::apply(
                    state,
                    arguments.get(owner_parameter).and_then(Option::as_deref),
                    source,
                );
            }
            continue;
        }
        match mode {
            ResourceParameterMode::Borrowed | ResourceParameterMode::Out { .. } => {}
            ResourceParameterMode::Owned { nullable } => {
                let Some(source) = source else {
                    report_unsupported_contract(function, line, called, diagnostics);
                    continue;
                };
                require_live_resource(function, line, source, nullable, state, diagnostics);
            }
            ResourceParameterMode::Consumed { nullable } => {
                let Some(source) = source else {
                    report_unsupported_contract(function, line, called, diagnostics);
                    continue;
                };
                apply_resource_action(
                    function,
                    line,
                    source,
                    state,
                    acquisition_lines,
                    diagnostics,
                    true,
                    nullable,
                );
            }
            ResourceParameterMode::Released { nullable } => {
                let Some(source) = source else {
                    report_unsupported_contract(function, line, called, diagnostics);
                    continue;
                };
                // A struct destructor contract (`resource_released(p, ...)`)
                // other than a raw flat allocator (`free` / `flb_free` / etc.)
                // does not state whether it also frees `p`'s linked fields.
                // Fail-closed: record `Unsupported` (`Unknown`, never `Safe`)
                // and withdraw live `field_links` children so `report_leaks`
                // does not promote unmodeled sub-field custody into a
                // false-positive `Leak` (`Unsafe`). Raw allocators still
                // accuse leaked linked fields. A declaration that states the
                // member custody of `source` (member-path states or release
                // arms, `member_stated`) is not this case: the callback route
                // decides or refuses each linked path after this call.
                let is_raw_flat_free = matches!(
                    called,
                    "free" | "flb_free" | "cfl_free" | "mk_mem_free" | "rd_free" | "cio_mem_free"
                );
                if !is_raw_flat_free
                    && !member_stated.contains(source)
                    && let Some(pointer) = state.pointers.get(source)
                {
                    let mut has_linked_fields = false;
                    let mut linked_children = BTreeSet::new();
                    for &owner in &pointer.targets {
                        if let Some(fields) = state.field_links.get(&owner) {
                            for &child in fields.values().flatten() {
                                has_linked_fields = true;
                                if state
                                    .resources
                                    .get(&child)
                                    .is_some_and(|&status| status & LIVE != 0)
                                {
                                    linked_children.insert(child);
                                }
                            }
                        }
                    }
                    if has_linked_fields {
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::Unsupported {
                                description: format!(
                                    "release of `{source}` through `{called}` with linked fields; sub-field custody is unmodeled"
                                ),
                            },
                        });
                        if !linked_children.is_empty() {
                            refused_operands::withdraw(state, &linked_children);
                        }
                    }
                }
                check_event_registration_on_release(
                    function,
                    line,
                    source,
                    state,
                    acquisition_lines,
                    diagnostics,
                );
                apply_resource_action(
                    function,
                    line,
                    source,
                    state,
                    acquisition_lines,
                    diagnostics,
                    false,
                    nullable,
                );
                clear_member_slots_for_pointer(state, source);
            }
            ResourceParameterMode::ReleasedIfHeap { nullable } => {
                let Some(source) = source else {
                    report_unsupported_contract(function, line, called, diagnostics);
                    continue;
                };
                // Card U2 (§C04.25): origin-dispatched destructor.
                // 1. Structural non-heap address (`&local`, `&parent->field`,
                //    `&local.field`): treat as in-place teardown (`Borrowed`)
                //    without requiring or forging heap custody. Refuse
                //    fail-closed if `&name` takes the address of a variable
                //    that itself holds a tracked pointer.
                if let Some(target) = source.strip_prefix('&') {
                    let is_member = target.contains("->") || target.contains('.');
                    if !is_member && state.pointers.contains_key(target) {
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::Unsupported {
                                description: format!(
                                    "origin of argument `{source}` to `resource_released_if_heap` is unproved"
                                ),
                            },
                        });
                        if let Some(pointer) = state.pointers.get(target).cloned() {
                            mark_unresolved_effect(state, &pointer);
                        }
                    } else if !is_member {
                        clear_member_slots_for_key(state, source);
                    }
                    continue;
                }
                // 2. Non-address-of argument: must be a tracked heap-owned
                //    handle (or known NULL when `nullable`). Any unproved or
                //    merged origin refuses fail-closed as `Unknown`.
                let pointer = state
                    .pointers
                    .get(source)
                    .cloned()
                    .unwrap_or(AbstractPointer {
                        targets: BTreeSet::new(),
                        unknown: true,
                        may_be_null: true,
                        derivation: Derivation::Identity,
                    });
                if pointer.unknown || (pointer.targets.is_empty() && !nullable) {
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line,
                        kind: LegacyDiagnosticKind::Unsupported {
                            description: format!(
                                "origin of argument `{source}` to `resource_released_if_heap` is unproved"
                            ),
                        },
                    });
                    mark_unresolved_effect(state, &pointer);
                    continue;
                }
                // 3. Tracked heap handle (or known NULL when `nullable`):
                //    discharge identically to `ResourceParameterMode::Released`.
                let is_raw_flat_free = matches!(
                    called,
                    "free" | "flb_free" | "cfl_free" | "mk_mem_free" | "rd_free" | "cio_mem_free"
                );
                if !is_raw_flat_free && !member_stated.contains(source) {
                    let mut has_linked_fields = false;
                    let mut linked_children = BTreeSet::new();
                    for &owner in &pointer.targets {
                        if let Some(fields) = state.field_links.get(&owner) {
                            for &child in fields.values().flatten() {
                                has_linked_fields = true;
                                if state
                                    .resources
                                    .get(&child)
                                    .is_some_and(|&status| status & LIVE != 0)
                                {
                                    linked_children.insert(child);
                                }
                            }
                        }
                    }
                    if has_linked_fields {
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::Unsupported {
                                description: format!(
                                    "release of `{source}` through `{called}` with linked fields; sub-field custody is unmodeled"
                                ),
                            },
                        });
                        if !linked_children.is_empty() {
                            refused_operands::withdraw(state, &linked_children);
                        }
                    }
                }
                check_event_registration_on_release(
                    function,
                    line,
                    source,
                    state,
                    acquisition_lines,
                    diagnostics,
                );
                apply_resource_action(
                    function,
                    line,
                    source,
                    state,
                    acquisition_lines,
                    diagnostics,
                    false,
                    nullable,
                );
                clear_member_slots_for_pointer(state, source);
            }
            ResourceParameterMode::Stored {
                owner_parameter,
                nullable,
            } => {
                let owner = arguments.get(owner_parameter).and_then(Option::as_deref);
                let (Some(source), Some(owner)) = (source, owner) else {
                    report_unsupported_contract(function, line, called, diagnostics);
                    continue;
                };
                attach_contained_resource(
                    function,
                    line,
                    owner,
                    source,
                    nullable,
                    state,
                    acquisition_lines,
                    diagnostics,
                );
            }
            ResourceParameterMode::Removed {
                owner_parameter,
                nullable,
            } => {
                let owner = arguments.get(owner_parameter).and_then(Option::as_deref);
                let (Some(source), Some(owner)) = (source, owner) else {
                    report_unsupported_contract(function, line, called, diagnostics);
                    refused_removal::apply(state, owner, source);
                    continue;
                };
                detach_contained_resource(
                    function,
                    line,
                    owner,
                    source,
                    nullable,
                    state,
                    acquisition_lines,
                    diagnostics,
                );
            }
        }
    }

    // Card V1 (§C04.29, `QCore.EventLoopConcurrency`): apply event-loop
    // registration / unregistration effects against pre-call argument bindings.
    if !contract.event_registrations.is_empty() {
        apply_event_registrations(
            function,
            line,
            called,
            arguments,
            &contract.event_registrations,
            state,
            acquisition_lines,
            diagnostics,
        );
    }

    // Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`): snapshot and
    // validate entry states for `resource_consumed_on_nonnull_result` before
    // `contract.result` mutates `destination` (which may alias `p`).
    let pending_handoff_sites = if contract.ptr_nullness_handoffs.is_empty() {
        Vec::new()
    } else {
        snapshot_and_check_ptr_nullness_handoffs(
            function,
            line,
            called,
            arguments,
            &contract.ptr_nullness_handoffs,
            state,
            acquisition_lines,
            diagnostics,
        )
    };
    // Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`): snapshot
    // and validate entry states for `resource_released_on_return` before
    // `contract.result` mutates `destination`.
    let pending_conditional_release_sites = if contract.conditional_releases.is_empty() {
        Vec::new()
    } else {
        snapshot_and_check_conditional_releases(
            function,
            line,
            called,
            arguments,
            &contract.conditional_releases,
            state,
            acquisition_lines,
            diagnostics,
        )
    };

    match contract.result {
        ResourceReturnMode::Removed { .. } => {
            if let (Some(destination), Some(pointer)) = (destination, restored) {
                if is_indirect_place(destination) {
                    report_unsupported_contract(function, line, called, diagnostics);
                    mark_unresolved_effect(state, &pointer);
                } else {
                    state.pointers.insert(destination.to_owned(), pointer);
                }
            }
        }
        ResourceReturnMode::None => {
            if let Some(effect) = &contract.struct_field_arena_return {
                // Card U11 / Z1 (§C04.24.2 / §C04.32): dispatch on the static
                // nullness of `base` and `base->field` via the Lean-verified
                // `resolve_struct_field_arena` decision table
                // (`QCore.StructFieldArenaReturn`).
                use qcore_contract::struct_field_arena::{
                    BasePtrState, FieldArenaState, StructFieldArenaDecision,
                    resolve_struct_field_arena,
                };
                let arg = arguments.get(effect.base_param).and_then(Option::as_deref);
                let base_state = match arg {
                    None => BasePtrState::Unknown,
                    Some("0") => BasePtrState::Null,
                    Some(source) if source.starts_with('&') => BasePtrState::NonNull,
                    Some(source) => {
                        if let Some(pointer) = state.pointers.get(source) {
                            if pointer.targets.is_empty() && !pointer.unknown && pointer.may_be_null
                            {
                                BasePtrState::Null
                            } else if !pointer.unknown
                                && !pointer.targets.is_empty()
                                && !pointer.may_be_null
                                && !pointer
                                    .targets
                                    .iter()
                                    .any(|site| state.nullable_sites.contains(site))
                            {
                                BasePtrState::NonNull
                            } else {
                                BasePtrState::Unknown
                            }
                        } else if state.guarded_null.contains(source) {
                            BasePtrState::Null
                        } else if state.guarded_nonnull.contains(source) {
                            BasePtrState::NonNull
                        } else {
                            BasePtrState::Unknown
                        }
                    }
                };
                let field_place = match arg {
                    Some(source) if source.starts_with('&') => {
                        let local = &source[1..];
                        Some(format!("{local}.{}", effect.field_name))
                    }
                    Some(source) if source != "0" => {
                        Some(format!("{source}->{}", effect.field_name))
                    }
                    _ => None,
                };
                let field_state = match field_place.as_deref() {
                    None => FieldArenaState::Unknown,
                    Some(place) => {
                        if let Some(pointer) = state.pointers.get(place) {
                            if pointer.targets.is_empty() && !pointer.unknown && pointer.may_be_null
                            {
                                FieldArenaState::ProvedNull
                            } else if !pointer.unknown
                                && !pointer.targets.is_empty()
                                && !pointer.may_be_null
                                && !pointer
                                    .targets
                                    .iter()
                                    .any(|site| state.nullable_sites.contains(site))
                            {
                                FieldArenaState::ProvedNonNull
                            } else {
                                FieldArenaState::Unknown
                            }
                        } else if state.guarded_null.contains(place) {
                            FieldArenaState::ProvedNull
                        } else if state.guarded_nonnull.contains(place) {
                            FieldArenaState::ProvedNonNull
                        } else {
                            FieldArenaState::Unknown
                        }
                    }
                };
                match resolve_struct_field_arena(
                    effect.base_param,
                    0,
                    base_state,
                    field_state,
                    effect.nullable,
                ) {
                    StructFieldArenaDecision::ReturnOwned { nullable } => {
                        let (Some(destination), Some(site)) = (destination, sites.next()) else {
                            report_unsupported_contract(function, line, called, diagnostics);
                            finalize_ptr_nullness_handoffs(
                                function,
                                line,
                                called,
                                None,
                                contract.result,
                                &pending_handoff_sites,
                                state,
                                diagnostics,
                            );
                            return;
                        };
                        create_resource(state, destination, site, nullable);
                        state.arena_borrowed.remove(destination);
                    }
                    StructFieldArenaDecision::ReturnArenaBorrowed { nullable, .. } => {
                        let _ = sites.next();
                        if let Some(destination) =
                            destination.filter(|place| is_indirect_place(place))
                        {
                            let base = field_place
                                .as_deref()
                                .and_then(|place| state.pointers.get(place))
                                .or_else(|| {
                                    arg.filter(|s| !s.starts_with('&'))
                                        .and_then(|base| state.pointers.get(base))
                                })
                                .cloned()
                                .unwrap_or(AbstractPointer {
                                    unknown: true,
                                    ..AbstractPointer::default()
                                });
                            diagnostics.insert(LegacyDiagnostic {
                                function: function.to_owned(),
                                line,
                                kind: LegacyDiagnosticKind::UnknownAlias {
                                    variable: destination.to_owned(),
                                },
                            });
                            mark_unresolved_effect(state, &base);
                        } else if let Some(destination) = destination {
                            let base = field_place
                                .as_deref()
                                .and_then(|place| state.pointers.get(place))
                                .or_else(|| {
                                    arg.filter(|s| !s.starts_with('&'))
                                        .and_then(|base| state.pointers.get(base))
                                })
                                .cloned();
                            let derived = derive_pointer(
                                base.as_ref(),
                                DerivedExtent::Borrowed,
                                nullable,
                                false,
                            );
                            state.pointers.insert(destination.to_owned(), derived);
                            state.arena_borrowed.insert(destination.to_owned(), line);
                        }
                    }
                    StructFieldArenaDecision::RefuseUnknown => {
                        let _ = sites.next();
                        let field_desc =
                            field_place.as_deref().unwrap_or(effect.field_name.as_str());
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::Unsupported {
                                description: format!(
                                    "struct-field-arena-nullness-undecided: nullness of `{field_desc}` at `{called}` is unknown"
                                ),
                            },
                        });
                        state.unmodeled = true;
                        if let Some(destination) = destination {
                            state.pointers.remove(destination);
                            state.arena_borrowed.remove(destination);
                        }
                    }
                }
            } else if let Some(effect) = &contract.multi_parent_borrow {
                // Card U13 / AA1 (§C04.15.2 / §C04.33): resolve the multi-parent
                // borrowed view via the Lean-verified `resolve_multi_parent_borrow`
                // decision table (`QCore.MultiParentBorrow`).
                use qcore_contract::multi_parent_borrow::{
                    MultiParentBorrowDecision, ParentState, resolve_multi_parent_borrow,
                };
                if let Some(destination) = destination.filter(|place| is_indirect_place(place)) {
                    let mut combined = AbstractPointer {
                        unknown: effect.parent_params.is_empty(),
                        ..AbstractPointer::default()
                    };
                    for &param_idx in &effect.parent_params {
                        if let Some(ptr) = arguments
                            .get(param_idx)
                            .and_then(Option::as_deref)
                            .and_then(|base| state.pointers.get(base))
                        {
                            combined.targets.extend(ptr.targets.iter().copied());
                            combined.unknown |= ptr.unknown;
                        } else {
                            combined.unknown = true;
                        }
                    }
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line,
                        kind: LegacyDiagnosticKind::UnknownAlias {
                            variable: destination.to_owned(),
                        },
                    });
                    mark_unresolved_effect(state, &combined);
                } else {
                    let mut parent_states = Vec::with_capacity(effect.parent_params.len());
                    let mut parent_sites = BTreeSet::new();
                    let mut has_unknown_parent = false;
                    for &param_idx in &effect.parent_params {
                        let arg = arguments.get(param_idx).and_then(Option::as_deref);
                        let pstate = match arg.and_then(|source| state.pointers.get(source)) {
                            Some(pointer) if !pointer.unknown && !pointer.targets.is_empty() => {
                                parent_sites.extend(pointer.targets.iter().copied());
                                if pointer.targets.iter().any(|site| {
                                    state.resources.get(site).copied().unwrap_or(0) & RELEASED != 0
                                }) {
                                    ParentState::Released
                                } else if pointer.targets.iter().any(|site| {
                                    state.unresolved_effect_sites.contains(site)
                                        || state.resources.get(site).copied().unwrap_or(0) & LIVE
                                            == 0
                                }) {
                                    has_unknown_parent = true;
                                    ParentState::Unknown
                                } else {
                                    ParentState::Live
                                }
                            }
                            _ => {
                                has_unknown_parent = true;
                                ParentState::Unknown
                            }
                        };
                        parent_states.push(pstate);
                    }
                    match resolve_multi_parent_borrow(&parent_states, effect.nullable) {
                        MultiParentBorrowDecision::BorrowedLive { nullable } => {
                            if let Some(destination) = destination {
                                let derived = AbstractPointer {
                                    targets: parent_sites.clone(),
                                    unknown: false,
                                    may_be_null: nullable,
                                    derivation: Derivation::Derived {
                                        extent: DerivedExtent::Borrowed,
                                        const_dropped: false,
                                        nullable,
                                        stepped: Stepped::No,
                                    },
                                };
                                state.pointers.insert(destination.to_owned(), derived);
                                state.arena_borrowed.remove(destination);
                                state.multi_parent_borrows.insert(
                                    destination.to_owned(),
                                    MultiParentBorrowBinding {
                                        parent_sites,
                                        has_unknown_parent: false,
                                        acq_line: line,
                                        nullable,
                                    },
                                );
                            }
                        }
                        MultiParentBorrowDecision::Dangling => {
                            if let Some(destination) = destination {
                                let derived = AbstractPointer {
                                    targets: parent_sites.clone(),
                                    unknown: false,
                                    may_be_null: effect.nullable,
                                    derivation: Derivation::Derived {
                                        extent: DerivedExtent::Borrowed,
                                        const_dropped: false,
                                        nullable: effect.nullable,
                                        stepped: Stepped::No,
                                    },
                                };
                                state.pointers.insert(destination.to_owned(), derived);
                                state.arena_borrowed.remove(destination);
                                state.multi_parent_borrows.insert(
                                    destination.to_owned(),
                                    MultiParentBorrowBinding {
                                        parent_sites,
                                        has_unknown_parent,
                                        acq_line: line,
                                        nullable: effect.nullable,
                                    },
                                );
                            }
                        }
                        MultiParentBorrowDecision::RefuseUnknown => {
                            diagnostics.insert(LegacyDiagnostic {
                                function: function.to_owned(),
                                line,
                                kind: LegacyDiagnosticKind::Unsupported {
                                    description: format!(
                                        "multi-parent-borrow-parent-unknown: liveness of candidate parent(s) at `{called}` is unknown"
                                    ),
                                },
                            });
                            state.unmodeled = true;
                            if let Some(destination) = destination {
                                let derived = AbstractPointer {
                                    targets: parent_sites.clone(),
                                    unknown: true,
                                    may_be_null: effect.nullable,
                                    derivation: Derivation::Derived {
                                        extent: DerivedExtent::Borrowed,
                                        const_dropped: false,
                                        nullable: effect.nullable,
                                        stepped: Stepped::No,
                                    },
                                };
                                state.pointers.insert(destination.to_owned(), derived);
                                state.arena_borrowed.remove(destination);
                                state.multi_parent_borrows.insert(
                                    destination.to_owned(),
                                    MultiParentBorrowBinding {
                                        parent_sites,
                                        has_unknown_parent: true,
                                        acq_line: line,
                                        nullable: effect.nullable,
                                    },
                                );
                            }
                        }
                    }
                }
            } else {
                // The result carries no custody, so the destination holds no
                // resource afterwards. Dropping the binding — rather than leaving
                // the previous one in place — keeps a stale alias from covering for
                // a resource the assignment actually dropped.
                if let Some(destination) = destination {
                    state.pointers.remove(destination);
                }
            }
        }
        ResourceReturnMode::Owned { nullable } => {
            // Card W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL: when an owned-nullable
            // summary proves that parameter `k == NULL` implies a `NULL` return
            // without acquiring/escaping any resource, and actual argument `k`
            // is definitely `NULL`, bind the destination as definitely `NULL`
            // with no fresh owned allocation. Non-null or unknown/may-be-null
            // actuals fall through unchanged to ordinary owned/nullable.
            if nullable
                && contract
                    .null_when_param_null
                    .iter()
                    .any(|&param_idx| argument_is_definitely_null(state, arguments, param_idx))
            {
                let _ = sites.next();
                if let Some(destination) = destination {
                    state.pointers.insert(
                        destination.to_owned(),
                        AbstractPointer {
                            targets: BTreeSet::new(),
                            unknown: false,
                            may_be_null: true,
                            derivation: Derivation::Identity,
                        },
                    );
                    state.guarded_nonnull.remove(destination);
                    state.guarded_null.remove(destination);
                }
            } else {
                let (Some(destination), Some(site)) = (destination, sites.next()) else {
                    report_unsupported_contract(function, line, called, diagnostics);
                    finalize_ptr_nullness_handoffs(
                        function,
                        line,
                        called,
                        None,
                        contract.result,
                        &pending_handoff_sites,
                        state,
                        diagnostics,
                    );
                    return;
                };
                create_resource(state, destination, site, nullable);
                // Card REFCOUNT-RESOURCE-KIND (rule 13b): a reference-returning
                // call starts an acquired family.
                if contract.result_kind == ResourceKind::Reference {
                    reference_route::acquired(state, site);
                }
            }
        }
        ResourceReturnMode::Reallocated {
            parameter,
            nullable,
        } => {
            let source = arguments.get(parameter).and_then(Option::as_deref);
            let (Some(destination), Some(source), Some(site)) = (destination, source, sites.next())
            else {
                report_unsupported_contract(function, line, called, diagnostics);
                return;
            };
            let Some(old) = state.pointers.get(source).cloned() else {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: source.to_owned(),
                    },
                });
                return;
            };
            let input_nullable = matches!(
                contract.parameters.get(parameter),
                Some(ResourceParameterMode::Owned { nullable: true })
            );
            if old.unknown || old.targets.len() > 1 || (old.targets.is_empty() && !input_nullable) {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: source.to_owned(),
                    },
                });
                mark_unresolved_effect(state, &old);
                return;
            }
            create_resource(state, destination, site, nullable);
            state
                .conditional_replacements
                .insert(site, old.targets.clone());
            if !nullable {
                finalize_replacement_success(state, site);
            }
        }
        ResourceReturnMode::Derived {
            parameter,
            extent,
            nullable,
            const_dropped,
        } => {
            // A discarded derived result binds nothing and owns nothing, which
            // is exactly a discarded `None`. One written through an out slot
            // is refused, as a derived `*out = p;` is in `transfer`.
            if let Some(destination) = destination.filter(|place| is_indirect_place(place)) {
                let base = arguments
                    .get(parameter)
                    .and_then(Option::as_deref)
                    .and_then(|base| state.pointers.get(base))
                    .cloned()
                    .unwrap_or(AbstractPointer {
                        unknown: true,
                        ..AbstractPointer::default()
                    });
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UnknownAlias {
                        variable: destination.to_owned(),
                    },
                });
                mark_unresolved_effect(state, &base);
            } else if let Some(destination) = destination {
                let base = arguments
                    .get(parameter)
                    .and_then(Option::as_deref)
                    .and_then(|base| state.pointers.get(base))
                    .cloned();
                let derived = derive_pointer(base.as_ref(), extent, nullable, const_dropped);
                state.pointers.insert(destination.to_owned(), derived);
            }
        }
        ResourceReturnMode::ArenaOrOwned {
            arena_param,
            nullable,
        } => {
            // Card U3 (§C04.24): dispatch on the static nullness of the arena
            // actual via the Lean-verified `resolve_arena_actual` decision
            // table (`QCore.ArenaConditionalReturn`).
            use qcore_contract::arena_conditional::{
                ArenaActual, ArenaReturnDecision, resolve_arena_actual,
            };
            let arg = arguments.get(arena_param).and_then(Option::as_deref);
            let actual = match arg {
                None => ArenaActual::Unknown,
                Some("0") => ArenaActual::Null,
                Some(source) if source.starts_with('&') => ArenaActual::NonNull(0),
                Some(source) => {
                    if let Some(pointer) = state.pointers.get(source) {
                        if pointer.targets.is_empty() && !pointer.unknown && pointer.may_be_null {
                            ArenaActual::Null
                        } else if !pointer.unknown
                            && !pointer.targets.is_empty()
                            && !pointer.may_be_null
                            && !pointer
                                .targets
                                .iter()
                                .any(|site| state.nullable_sites.contains(site))
                        {
                            let arena_id = pointer.targets.first().copied().unwrap_or(0) as u64;
                            ArenaActual::NonNull(arena_id)
                        } else {
                            ArenaActual::Unknown
                        }
                    } else if state.guarded_null.contains(source) {
                        ArenaActual::Null
                    } else if state.guarded_nonnull.contains(source) {
                        ArenaActual::NonNull(0)
                    } else {
                        ArenaActual::Unknown
                    }
                }
            };
            match resolve_arena_actual(actual, nullable) {
                ArenaReturnDecision::HeapOwned { nullable } => {
                    let (Some(destination), Some(site)) = (destination, sites.next()) else {
                        report_unsupported_contract(function, line, called, diagnostics);
                        finalize_ptr_nullness_handoffs(
                            function,
                            line,
                            called,
                            None,
                            contract.result,
                            &pending_handoff_sites,
                            state,
                            diagnostics,
                        );
                        return;
                    };
                    create_resource(state, destination, site, nullable);
                    state.arena_borrowed.remove(destination);
                }
                ArenaReturnDecision::BorrowedFromArena { nullable, .. } => {
                    let _ = sites.next();
                    if let Some(destination) = destination.filter(|place| is_indirect_place(place))
                    {
                        let base = arg
                            .filter(|s| !s.starts_with('&'))
                            .and_then(|base| state.pointers.get(base))
                            .cloned()
                            .unwrap_or(AbstractPointer {
                                unknown: true,
                                ..AbstractPointer::default()
                            });
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::UnknownAlias {
                                variable: destination.to_owned(),
                            },
                        });
                        mark_unresolved_effect(state, &base);
                    } else if let Some(destination) = destination {
                        let base = arg
                            .filter(|s| !s.starts_with('&'))
                            .and_then(|base| state.pointers.get(base))
                            .cloned();
                        let derived =
                            derive_pointer(base.as_ref(), DerivedExtent::Borrowed, nullable, false);
                        state.pointers.insert(destination.to_owned(), derived);
                        state.arena_borrowed.insert(destination.to_owned(), line);
                    }
                }
                ArenaReturnDecision::RefuseUnknown => {
                    let _ = sites.next();
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line,
                        kind: LegacyDiagnosticKind::Unsupported {
                            description: format!(
                                "arena-nullness-undecided: nullness of arena argument to `{called}` is unknown"
                            ),
                        },
                    });
                    state.unmodeled = true;
                    if let Some(destination) = destination {
                        state.pointers.remove(destination);
                        state.arena_borrowed.remove(destination);
                    }
                }
            }
        }
    }

    if !pending_handoff_sites.is_empty() {
        finalize_ptr_nullness_handoffs(
            function,
            line,
            called,
            destination,
            contract.result,
            &pending_handoff_sites,
            state,
            diagnostics,
        );
    }
    if !pending_conditional_release_sites.is_empty() {
        finalize_conditional_releases(
            function,
            line,
            called,
            destination,
            &pending_conditional_release_sites,
            state,
            diagnostics,
        );
    }

    for (index, mode) in contract.parameters.iter().copied().enumerate() {
        if let ResourceParameterMode::Out { nullable } = mode {
            let source = arguments.get(index).and_then(Option::as_deref);
            let (Some(destination), Some(site)) = (source, sites.next()) else {
                report_unsupported_contract(function, line, called, diagnostics);
                continue;
            };
            create_resource(state, destination, site, nullable);
        }
    }

    // Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`): record
    // pending conditional out-parameter allocations correlated with the integer
    // return value. On a discarded return value or unmodeled out-slot, fail
    // closed immediately (`Unknown`).
    for effect in &contract.callback_return_outs {
        let out_slot = arguments.get(effect.out_param).and_then(Option::as_deref);
        let site = sites.next();
        match (destination, out_slot, site) {
            (Some(result_var), Some(out_slot), Some(site)) => {
                state
                    .pending_callback_return_outs
                    .insert(PendingCallbackReturnOut {
                        result_var: result_var.to_owned(),
                        out_slot: out_slot.to_owned(),
                        out_param: effect.out_param,
                        site,
                        return_relation: effect.return_relation,
                        nullable: effect.nullable,
                        call_line: line,
                        called: called.to_owned(),
                    });
            }
            (None, _, _) => {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "callback-return-out-result-untested: return value of `{called}` is discarded while conditional out-parameter allocation is pending"
                        ),
                    },
                });
                state.unmodeled = true;
            }
            _ => {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "callback-return-out-slot-unmodeled: out-parameter #{} of `{called}` is not a modeled slot address",
                            effect.out_param
                        ),
                    },
                });
                state.unmodeled = true;
            }
        }
    }

    // Card U11 / Z1 (§C04.24.2 / §C04.32, `QCore.StructFieldArenaReturn` &
    // Card S3 §C04.27): invalidate guarded struct-field nullness facts rooted
    // at any call argument unless `contract.field_unchanged` proves that exact
    // single-level field invariant across the call.
    if !state.guarded_null.is_empty() || !state.guarded_nonnull.is_empty() {
        for (param_idx, arg) in arguments.iter().enumerate() {
            let Some(base) = arg.as_deref() else {
                continue;
            };
            let prefix = if let Some(local) = base.strip_prefix('&') {
                format!("{local}.")
            } else if base != "0" {
                format!("{base}->")
            } else {
                continue;
            };
            let preserved = |field: &str| {
                contract.field_unchanged.iter().any(|effect| {
                    effect.param_index == param_idx
                        && effect.field_path.len() == 1
                        && effect.field_path[0] == field
                })
            };
            state
                .guarded_null
                .retain(|key| key.strip_prefix(&prefix).is_none_or(preserved));
            state
                .guarded_nonnull
                .retain(|key| key.strip_prefix(&prefix).is_none_or(preserved));
        }
    }
}

/// The binding a declared derived result gives its destination (card
/// W43-LIBC-RESULT-ALIAS).
///
/// It shares the base binding's targets, so releasing the base invalidates it
/// through the ordinary site status, and it creates no site and changes no
/// resource. A base this projection does not track (an untracked name, a
/// string literal, the address of a plain name) gives an *unknown* derived
/// binding: nothing it could denote is resolved, so it supports no claim, and
/// it is still a derived binding, so it can never be escaped or released as if
/// it owned something. A derived pointer derived again stays derived: interior
/// unless both steps are exact, `const_dropped` if either step dropped it,
/// relatively `nullable` if either step may return NULL (card
/// W43-RESULT-ALIAS-RETURNED), and `Mixed` over a mixed base.
pub(super) fn derive_pointer(
    base: Option<&AbstractPointer>,
    extent: DerivedExtent,
    nullable: bool,
    const_dropped: bool,
) -> AbstractPointer {
    let Some(base) = base else {
        return AbstractPointer {
            targets: BTreeSet::new(),
            unknown: true,
            // Card SLOT-MOVE-AND-INTERIOR-BORROW (rule 12y): a borrowed
            // result's nullness is the declaration's own (§C04.3.1 rule 4).
            may_be_null: extent != DerivedExtent::Borrowed || nullable,
            derivation: Derivation::Derived {
                extent,
                const_dropped,
                nullable,
                stepped: Stepped::No,
            },
        };
    };
    let derivation = match base.derivation {
        Derivation::Identity => Derivation::Derived {
            extent,
            const_dropped,
            nullable,
            stepped: Stepped::No,
        },
        Derivation::Derived {
            extent: base_extent,
            const_dropped: base_dropped,
            nullable: base_nullable,
            // Card W43-INDEX-TRAVERSAL: a result derived from a stepped
            // pointer keeps its step, so it never joins an unstepped family
            // and a result that may sit at the object's start stays `Any`.
            stepped,
        } => Derivation::Derived {
            // Card SLOT-MOVE-AND-INTERIOR-BORROW (rule 12y): a pointer derived
            // from a borrow, or borrowed from a derived pointer, is a borrow.
            extent: if base_extent == DerivedExtent::Borrowed || extent == DerivedExtent::Borrowed {
                DerivedExtent::Borrowed
            } else if base_extent == DerivedExtent::Exact && extent == DerivedExtent::Exact {
                DerivedExtent::Exact
            } else {
                DerivedExtent::Interior
            },
            const_dropped: const_dropped || base_dropped,
            nullable: nullable || base_nullable,
            stepped,
        },
        Derivation::Mixed => Derivation::Mixed,
    };
    AbstractPointer {
        targets: base.targets.clone(),
        unknown: base.unknown,
        // Card SLOT-MOVE-AND-INTERIOR-BORROW (rule 12y): a borrowed result's
        // nullness is the declaration's own (§C04.3.1 rule 4).
        may_be_null: if matches!(
            derivation,
            Derivation::Derived {
                extent: DerivedExtent::Borrowed,
                ..
            }
        ) {
            nullable
        } else {
            base.may_be_null || nullable
        },
        derivation,
    }
}

/// The derived arm of an exit's escape in `observe_exit`: a known binding over
/// exactly one site, derived with a movement of `No` or `Forward`, is reported
/// as [`ReturnedValue::Derived`]; every other binding is left to the later
/// arms, which report each non-identity binding as ambiguous.
///
/// Card W43-RESULT-ALIAS-RETURNED reports the derived binding; the
/// W43-INDEX-TRAVERSAL integration excludes `Stepped::Any`: a pointer that may
/// sit at its object's start is not reported as derived, so no inferred
/// summary publishes it and no caller can be accused of releasing it. Card
/// **FQ-51** made this its own function, unchanged, so that
/// `tests/vectors/traversal_exit_publication.vectors.json` binds it to
/// `QCore.IndexTraversal.publish` (`an_any_stepped_exit_is_never_published_derived`,
/// `a_forward_stepped_exit_is_published_interior_or_borrowed`).
pub(super) fn published_derived_exit(pointer: &AbstractPointer) -> Option<ReturnedValue> {
    match pointer {
        AbstractPointer {
            targets,
            unknown: false,
            derivation:
                Derivation::Derived {
                    extent,
                    const_dropped,
                    nullable,
                    stepped: Stepped::No | Stepped::Forward,
                },
            ..
        } if targets.len() == 1 => Some(ReturnedValue::Derived {
            site: *targets.first().expect("one target"),
            extent: *extent,
            nullable: *nullable,
            const_dropped: *const_dropped,
        }),
        _ => None,
    }
}

/// Whether a custody-bearing position may *accuse* a derived pointer rather
/// than refuse: exactly an interior pointer that resolves to one identity,
/// handed to a release. Freeing a pointer into an object is not freeing the
/// object (C11 7.22.3.3p2 requires the value an allocator returned). An exact
/// alias is the base's own value, so releasing it is a release of the base
/// that this projection declines to credit, and is refused instead.
///
/// Card **TRAVERSAL-ACCUSABLE-GUARD-VECTOR-BINDING**: the `accusable` table in
/// `tests/vectors/traversal_exit_publication.vectors.json` binds this guard
/// exhaustively to `QCore.IndexTraversal.exitAccusable`.
pub(super) fn derived_release_is_accusable(
    mode: ResourceParameterMode,
    pointer: &AbstractPointer,
) -> bool {
    // Card W43-INDEX-TRAVERSAL: a stepped pointer that may sit at its
    // object's start (`Stepped::Any`) may be the value the allocator
    // returned, so its release is refused rather than accused.
    matches!(
        mode,
        ResourceParameterMode::Released { .. } | ResourceParameterMode::ReleasedIfHeap { .. }
    ) && matches!(
        pointer.derivation,
        Derivation::Derived {
            extent: DerivedExtent::Interior,
            stepped: Stepped::No | Stepped::Forward,
            ..
        }
    ) && !pointer.unknown
        && pointer.targets.len() == 1
}

/// A derived pointer at a custody-bearing position (card W43-LIBC-RESULT-ALIAS).
///
/// The effect is never applied: the base's obligation stays exactly as it was.
/// The accusable shape changes nothing here and is reported from the settled
/// states. Every other shape refuses: an `UnknownAlias`, and the pointer's
/// targets carry an unresolved effect, so no residual that depends on this
/// statement is claimed either way.
pub(super) fn derived_custody_refusal(
    function: &str,
    line: usize,
    source: &str,
    pointer: &AbstractPointer,
    mode: ResourceParameterMode,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    // Card U3 (§C04.24): releasing an arena-borrowed handle returned by
    // `resource_return_arena_or_owned` on a non-null arena is an invalid
    // release (`Unsafe`), matching
    // `QCore.ArenaConditionalReturn.nonnull_arm_free_is_refused`.
    if matches!(
        mode,
        ResourceParameterMode::Released { .. } | ResourceParameterMode::ReleasedIfHeap { .. }
    ) && let Some(&acq_line) = state.arena_borrowed.get(source)
        && !(pointer.targets.is_empty() && !pointer.unknown && pointer.may_be_null)
    {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::InvalidRelease {
                acquisition_line: acq_line,
            },
        });
        state.unmodeled = true;
        return;
    }
    // Card U13 / AA1 (§C04.15.2 / §C04.33): directly destroying a multi-parent
    // borrowed view returned by `resource_return_borrowed_from_any` is always
    // an invalid release (`Unsafe`), matching
    // `QCore.MultiParentBorrow.destroy_always_unsafe`.
    if matches!(
        mode,
        ResourceParameterMode::Released { .. } | ResourceParameterMode::ReleasedIfHeap { .. }
    ) && let Some(binding) = state.multi_parent_borrows.get(source)
        && !(pointer.targets.is_empty() && !pointer.unknown && pointer.may_be_null)
    {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::InvalidRelease {
                acquisition_line: binding.acq_line,
            },
        });
        state.unmodeled = true;
        return;
    }
    if derived_release_is_accusable(mode, pointer) {
        // Reported from the settled states. The path carries a violation
        // candidate, so its exits support no custody claim.
        state.unmodeled = true;
        return;
    }
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::UnknownAlias {
            variable: source.to_owned(),
        },
    });
    mark_unresolved_effect(state, pointer);
}

/// Card W43-DESCRIPTOR-RESOURCE-TRACKING: whether `source` is bound to some
/// identity whose kind is not `expected`.
pub(super) fn kind_mismatch(
    state: &AbstractState,
    source: &str,
    expected: ResourceKind,
    kinds: &BTreeMap<usize, ResourceKind>,
) -> bool {
    state.pointers.get(source).is_some_and(|pointer| {
        pointer
            .targets
            .iter()
            .any(|site| kind_of(kinds, *site) != expected)
    })
}

/// Card W43-DESCRIPTOR-RESOURCE-TRACKING: a custody position met an identity
/// of another kind. The effect is never applied. A release that resolves to
/// one identity is left for the settled pass to accuse
/// ([`report_kind_violations`]), and the path carries a violation candidate;
/// every other shape refuses with `UnknownAlias`, and the identities carry an
/// unresolved effect so no residual depending on this call is claimed.
pub(super) fn refuse_kind_mismatch(
    function: &str,
    line: usize,
    source: &str,
    mode: ResourceParameterMode,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let pointer = state.pointers.get(source).cloned().unwrap_or_default();
    if matches!(
        mode,
        ResourceParameterMode::Released { .. } | ResourceParameterMode::ReleasedIfHeap { .. }
    ) && pointer.derivation.is_identity()
        && !pointer.unknown
        && pointer.targets.len() == 1
    {
        state.unmodeled = true;
        return;
    }
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::UnknownAlias {
            variable: source.to_owned(),
        },
    });
    mark_unresolved_effect(state, &pointer);
}

/// Card W43-DESCRIPTOR-RESOURCE-TRACKING: refine one branch edge.
///
/// `None` for an instruction that is not a branch on a single name, and for a
/// null test of a name bound to an integer-carried identity, which refines
/// nothing (descriptor `0` is valid, so `if (fd)` says nothing about custody).
/// A validity test narrows exactly as a null test does, and only a binding that
/// resolves to one integer-carried identity: anything else is a refusal.
pub(super) fn refine_edge<'a>(
    instruction: &'a LegacyInstruction,
    edge: usize,
    state: &mut AbstractState,
    kinds: &BTreeMap<usize, ResourceKind>,
) -> Option<(&'a str, PointerRefinement)> {
    match instruction {
        LegacyInstruction::BranchOnNull {
            source,
            true_is_null,
        } => {
            let assume_null = if edge == 0 {
                *true_is_null
            } else {
                !*true_is_null
            };
            // Card MK-EVENT-DESCRIPTOR-QUANT (rule 38): a null test of a
            // cell-creating call's status witness decides its class.
            if super::descriptor_cells_route::refine(
                source,
                super::descriptor_cells_route::EdgeFact::Zero(assume_null),
                state,
            ) {
                return Some((source, PointerRefinement::Refined));
            }
            // Card CG25-RESOURCE-KINDS (rule 11v): a null test of an in-place
            // initialiser's status witness decides its storage: zero is
            // success (the obligation is certain), nonzero is failure (none).
            if let Some(storage) = in_place_custody::witnessed_storage(state, source) {
                return Some((source, refine_pointer_null(state, &storage, !assume_null)));
            }
            // Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`):
            // an integer zero/nonzero branch (`rc == 0` / `rc != 0` / `!rc`)
            // resolves pending callback-return out-parameter allocations.
            if !state.pending_callback_return_outs.is_empty() {
                use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
                let edge_rel = ReturnRelation::new(
                    if assume_null {
                        RelationOp::Eq
                    } else {
                        RelationOp::Ne
                    },
                    0,
                );
                if resolve_callback_return_outs(state, source, edge_rel) {
                    return Some((source, PointerRefinement::Refined));
                }
            }
            // Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`):
            // an integer zero/nonzero branch (`rc == 0` / `rc != 0` / `!rc`)
            // resolves pending conditional releases.
            if !state.pending_conditional_releases.is_empty() {
                use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
                let edge_rel = ReturnRelation::new(
                    if assume_null {
                        RelationOp::Eq
                    } else {
                        RelationOp::Ne
                    },
                    0,
                );
                if resolve_conditional_releases(state, source, edge_rel) {
                    return Some((source, PointerRefinement::Refined));
                }
            }
            if let Some((slot_name, guard)) = state.derived_out_witnesses.get(source).cloned() {
                use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
                let edge_rel = ReturnRelation::new(
                    if assume_null {
                        RelationOp::Eq
                    } else {
                        RelationOp::Ne
                    },
                    0,
                );
                if !edge_rel.meets(guard.negated())
                    && let Some(pointer) = state.pointers.get_mut(&slot_name)
                {
                    pointer.may_be_null = false;
                }
            }
            if carries_integer_identity(state, source, kinds) {
                return None;
            }
            Some((source, refine_pointer_null(state, source, assume_null)))
        }
        // Card CELL-GUARD-RESULT-RANGE-CHECKED (rule 38e): a comparison of a
        // status witness refines only the creation's class; every other
        // edge is a scalar condition's (nothing refined).
        LegacyInstruction::BranchOnResult {
            source,
            comparison,
            literal,
        } => {
            if let Some((slot_name, guard)) = state.derived_out_witnesses.get(source).cloned() {
                use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
                if let Ok(constant) = i64::try_from(*literal) {
                    let op = match comparison {
                        super::ResultComparison::Eq => RelationOp::Eq,
                        super::ResultComparison::Ne => RelationOp::Ne,
                        super::ResultComparison::Lt => RelationOp::Lt,
                        super::ResultComparison::Le => RelationOp::Le,
                        super::ResultComparison::Gt => RelationOp::Gt,
                        super::ResultComparison::Ge => RelationOp::Ge,
                    };
                    let rel = ReturnRelation::new(op, constant);
                    let edge_rel = if edge == 0 { rel } else { rel.negated() };
                    if !edge_rel.meets(guard.negated())
                        && let Some(pointer) = state.pointers.get_mut(&slot_name)
                    {
                        pointer.may_be_null = false;
                    }
                }
            }
            // Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`):
            // an integer comparison branch (`rc == k`, `rc < 0`, `rc >= 0`, ...)
            // resolves pending callback-return out-parameter allocations.
            if !state.pending_callback_return_outs.is_empty()
                && let Ok(constant) = i64::try_from(*literal)
            {
                use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
                let op = match comparison {
                    super::ResultComparison::Eq => RelationOp::Eq,
                    super::ResultComparison::Ne => RelationOp::Ne,
                    super::ResultComparison::Lt => RelationOp::Lt,
                    super::ResultComparison::Le => RelationOp::Le,
                    super::ResultComparison::Gt => RelationOp::Gt,
                    super::ResultComparison::Ge => RelationOp::Ge,
                };
                let rel = ReturnRelation::new(op, constant);
                let edge_rel = if edge == 0 { rel } else { rel.negated() };
                resolve_callback_return_outs(state, source, edge_rel);
            }
            // Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`):
            // an integer comparison branch (`rc == k`, `rc < 0`, `rc >= 0`, ...)
            // resolves pending conditional releases.
            if !state.pending_conditional_releases.is_empty()
                && let Ok(constant) = i64::try_from(*literal)
            {
                use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
                let op = match comparison {
                    super::ResultComparison::Eq => RelationOp::Eq,
                    super::ResultComparison::Ne => RelationOp::Ne,
                    super::ResultComparison::Lt => RelationOp::Lt,
                    super::ResultComparison::Le => RelationOp::Le,
                    super::ResultComparison::Gt => RelationOp::Gt,
                    super::ResultComparison::Ge => RelationOp::Ge,
                };
                let rel = ReturnRelation::new(op, constant);
                let edge_rel = if edge == 0 { rel } else { rel.negated() };
                resolve_conditional_releases(state, source, edge_rel);
            }
            super::descriptor_cells_route::refine(
                source,
                super::descriptor_cells_route::EdgeFact::Compared(
                    comparison.cmp(),
                    *literal,
                    edge == 0,
                ),
                state,
            );
            Some((source, PointerRefinement::Refined))
        }
        LegacyInstruction::BranchOnValidity {
            source,
            when_true,
            when_false,
        } => {
            let fact = descriptor_custody::edge_fact(*when_true, *when_false, edge);
            // Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`):
            // `rc < 0` / `rc >= 0` is lowered as `BranchOnValidity` (`Invalid`
            // = `rc < 0`, `Valid` = `rc >= 0`).
            if !state.pending_callback_return_outs.is_empty() {
                use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
                let edge_rel = match fact {
                    ValidityFact::Valid => Some(ReturnRelation::new(RelationOp::Ge, 0)),
                    ValidityFact::Invalid => Some(ReturnRelation::new(RelationOp::Lt, 0)),
                    ValidityFact::Unrefined => None,
                };
                if let Some(edge_rel) = edge_rel
                    && resolve_callback_return_outs(state, source, edge_rel)
                {
                    return Some((source, PointerRefinement::Refined));
                }
            }
            // Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`):
            // `rc < 0` / `rc >= 0` is lowered as `BranchOnValidity` (`Invalid`
            // = `rc < 0`, `Valid` = `rc >= 0`).
            if !state.pending_conditional_releases.is_empty() {
                use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
                let edge_rel = match fact {
                    ValidityFact::Valid => Some(ReturnRelation::new(RelationOp::Ge, 0)),
                    ValidityFact::Invalid => Some(ReturnRelation::new(RelationOp::Lt, 0)),
                    ValidityFact::Unrefined => None,
                };
                if let Some(edge_rel) = edge_rel
                    && resolve_conditional_releases(state, source, edge_rel)
                {
                    return Some((source, PointerRefinement::Refined));
                }
            }
            // Card MK-EVENT-DESCRIPTOR-QUANT (rule 38): a validity test of a
            // cell-creating call's descriptor-valued witness decides its class.
            if state.cell_witnesses.contains_key(source.as_str()) {
                let valid = match fact {
                    ValidityFact::Valid => Some(true),
                    ValidityFact::Invalid => Some(false),
                    ValidityFact::Unrefined => None,
                };
                if let Some(valid) = valid {
                    super::descriptor_cells_route::refine(
                        source,
                        super::descriptor_cells_route::EdgeFact::Valid(valid),
                        state,
                    );
                }
                return Some((source, PointerRefinement::Refined));
            }
            Some((source, refine_validity(state, source, fact, kinds)))
        }
        _ => None,
    }
}

/// Card W43-DESCRIPTOR-RESOURCE-TRACKING: narrow a descriptor's validity.
pub(super) fn refine_validity(
    state: &mut AbstractState,
    source: &str,
    fact: ValidityFact,
    kinds: &BTreeMap<usize, ResourceKind>,
) -> PointerRefinement {
    let assume_invalid = match fact {
        ValidityFact::Unrefined => return PointerRefinement::Refined,
        ValidityFact::Invalid => true,
        ValidityFact::Valid => false,
    };
    let Some(pointer) = state.pointers.get(source).cloned() else {
        // Nothing bound: an ordinary integer here, exactly as an untracked
        // name is in a null test.
        return PointerRefinement::Refined;
    };
    if pointer.targets.is_empty() && !pointer.unknown {
        // A number with no identity (after `fd = 0;`): nothing to narrow.
        return PointerRefinement::Refined;
    }
    if !pointer.derivation.is_identity()
        || pointer.unknown
        || pointer.targets.len() > 1
        || pointer
            .targets
            .iter()
            .any(|site| !kind_of(kinds, *site).is_integer())
    {
        return PointerRefinement::Unknown;
    }
    refine_pointer_null(state, source, assume_invalid)
}

/// Card **W43-DESCRIPTOR-RESOURCE-TRACKING**: the two kind violation
/// candidates, read from the settled incoming states for constraint 6's
/// reason — a binding's targets can still grow on a later iterate.
///
/// * A release whose actual resolves to exactly one identity of another kind:
///   `KindMismatchedRelease`. `refuse_kind_mismatch` already withheld the
///   effect, so the identity's own obligation stays open.
/// * A non-heap identity that resolves to exactly one site carrying the
///   `RELEASED` bit, used at a `Borrowed` position: `UseAfterClose` — the
///   `DoubleRelease` reading of the same bit. The heap kind keeps the
///   pre-existing `ALIAS-LOCALS-BORROW-LIVENESS` refusal and is not accused.
///
/// Nothing here changes a state; it only reports.
pub(super) fn report_kind_violations(
    cfg: &LegacyCfg,
    incoming: &[Option<AbstractState>],
    acquisition_lines: &BTreeMap<usize, usize>,
    kinds: &BTreeMap<usize, ResourceKind>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        let Some(state) = incoming[node_id].as_ref() else {
            continue;
        };
        let mut uses: Vec<(ResourceParameterMode, ResourceKind, &str)> = Vec::new();
        match &node.instruction {
            LegacyInstruction::ContractCall {
                arguments,
                contract,
                nested,
                ..
            } => {
                let calls = std::iter::once((arguments, contract)).chain(
                    nested
                        .iter()
                        .map(|nested| (&nested.arguments, &nested.contract)),
                );
                for (arguments, contract) in calls {
                    for (index, (mode, argument)) in
                        contract.parameters.iter().zip(arguments).enumerate()
                    {
                        if let Some(place) = argument.as_deref() {
                            uses.push((*mode, contract.parameter_kind(index), place));
                        }
                    }
                }
            }
            LegacyInstruction::Release { source } => uses.push((
                ResourceParameterMode::Released { nullable: false },
                ResourceKind::Heap,
                source,
            )),
            _ => continue,
        }
        for (mode, expected, place) in uses {
            let Some(pointer) = state.pointers.get(place) else {
                continue;
            };
            if !pointer.derivation.is_identity() || pointer.unknown || pointer.targets.len() != 1 {
                continue;
            }
            let Some(site) = pointer.targets.first().copied() else {
                continue;
            };
            let acquired = kind_of(kinds, site);
            let kind = match mode {
                ResourceParameterMode::Released { .. }
                | ResourceParameterMode::ReleasedIfHeap { .. }
                    if acquired != expected =>
                {
                    LegacyDiagnosticKind::KindMismatchedRelease {
                        acquisition_line: acquisition_line(acquisition_lines, site),
                        acquired,
                        released: expected,
                    }
                }
                // Card REFCOUNT-RESOURCE-KIND: a reference used after its
                // last drop is refused (rule 13b), never accused, as the
                // heap's use after release is.
                ResourceParameterMode::Borrowed
                    if !acquired.is_heap()
                        && acquired != ResourceKind::Reference
                        && state
                            .resources
                            .get(&site)
                            .is_some_and(|status| status & RELEASED != 0) =>
                {
                    LegacyDiagnosticKind::UseAfterClose {
                        acquisition_line: acquisition_line(acquisition_lines, site),
                        kind: acquired,
                    }
                }
                _ => continue,
            };
            diagnostics.insert(LegacyDiagnostic {
                function: cfg.function.clone(),
                line: node.line,
                kind,
            });
        }
    }
}

/// Card **W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL**: whether actual argument
/// `param_idx` is definitely `NULL` (literal `NULL`/`0`, a definitely-null
/// pointer state, or a `guarded_null` untracked pointer). Non-null, unknown,
/// or may-be-null actuals return `false` (fail-closed).
fn argument_is_definitely_null(
    state: &AbstractState,
    arguments: &[Option<String>],
    param_idx: usize,
) -> bool {
    match arguments.get(param_idx).and_then(Option::as_deref) {
        Some("0") => true,
        Some(source) if !source.starts_with('&') => {
            if let Some(pointer) = state.pointers.get(source) {
                pointer.targets.is_empty() && !pointer.unknown && pointer.may_be_null
            } else {
                state.guarded_null.contains(source)
            }
        }
        _ => false,
    }
}

pub(super) fn create_resource(
    state: &mut AbstractState,
    destination: &str,
    site: usize,
    nullable: bool,
) {
    // Acquisition sites may repeat in loops; retain prior uncertainty rather
    // than assuming this abstract site is a fresh runtime generation.
    widened_out_slot::record_co_live(state, site);
    state.resources.insert(site, LIVE);
    if nullable {
        state.nullable_sites.insert(site);
    } else {
        // Re-executing a non-null acquisition site in a loop is a strong
        // update. A predecessor on which the destination did not yet exist
        // must not permanently poison the fresh result as nullable.
        state.nullable_sites.remove(&site);
    }
    state.pointers.insert(
        destination.to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([site]),
            unknown: false,
            may_be_null: nullable,
            derivation: Derivation::Identity,
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn attach_contained_resource(
    function: &str,
    line: usize,
    owner: &str,
    source: &str,
    nullable: bool,
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let owner_live = require_live_resource(function, line, owner, false, state, diagnostics);
    let child_live = require_live_resource(function, line, source, nullable, state, diagnostics);
    let Some(children) = state.pointers.get(source).cloned() else {
        return;
    };
    // Rule 5l (7): a store under an owner this body never binds is refused
    // like one under an unresolved owner; the callee may have taken the child.
    let Some(owners) = state.pointers.get(owner).cloned() else {
        mark_unresolved_effect(state, &children);
        return;
    };
    if !owner_live || !child_live {
        mark_unresolved_effect(state, &children);
        return;
    }
    if owners.unknown || children.unknown || owners.targets.len() != 1 || children.targets.len() > 1
    {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: format!("{owner}/{source}"),
            },
        });
        if line > 0 {
            state.transfer_unknown_alias_lines.insert(line);
        }
        mark_unresolved_effect(state, &children);
        return;
    }
    let owner_site = *owners.targets.first().expect("one owner target");
    for child in children.targets {
        let status = state.resources.get(&child).copied().unwrap_or(0);
        if status & LIVE == 0 || status & CONTAINED != 0 || child == owner_site {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::CustodyConflict {
                    acquisition_line: acquisition_line(acquisition_lines, child),
                },
            });
            continue;
        }
        state.resources.insert(child, (status & !LIVE) | CONTAINED);
        state.contained.entry(owner_site).or_default().insert(child);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn detach_contained_resource(
    function: &str,
    line: usize,
    owner: &str,
    source: &str,
    nullable: bool,
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let owner_live = require_live_resource(function, line, owner, false, state, diagnostics);
    let Some(owners) = state.pointers.get(owner).cloned() else {
        refused_removal::apply(state, Some(owner), Some(source));
        return;
    };
    let Some(children) = state.pointers.get(source).cloned() else {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: source.to_owned(),
            },
        });
        refused_removal::apply(state, Some(owner), Some(source));
        return;
    };
    if !owner_live
        || owners.unknown
        || children.unknown
        || owners.targets.len() != 1
        // A call detaches one child, not every possible target of an alias
        // joined from different paths. Their correlation is not represented.
        || children.targets.len() > 1
        || (!nullable && (children.targets.is_empty() || children.may_be_null))
    {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: format!("{owner}/{source}"),
            },
        });
        refused_removal::apply(state, Some(owner), Some(source));
        return;
    }
    let owner_site = *owners.targets.first().expect("one owner target");
    for child in children.targets {
        let containing_owners = state
            .contained
            .iter()
            .filter_map(|(owner, children)| children.contains(&child).then_some(*owner))
            .collect::<BTreeSet<_>>();
        let status = state.resources.get(&child).copied().unwrap_or(0);
        // Every represented path must still own this exact child through the
        // owner. A joined CONTAINED|LIVE state includes an already-detached
        // path; removing the CONTAINED bit would erase its repeated removal.
        // The union of two different possible owners is not proof that the
        // requested owner contains the child on every represented path.
        if containing_owners != BTreeSet::from([owner_site]) || status != CONTAINED {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::CustodyConflict {
                    acquisition_line: acquisition_line(acquisition_lines, child),
                },
            });
            continue;
        }
        if let Some(contained) = state.contained.get_mut(&owner_site) {
            contained.remove(&child);
            if contained.is_empty() {
                state.contained.remove(&owner_site);
            }
        }
        widened_out_slot::record_co_live(state, child);
        state.resources.insert(child, (status & !CONTAINED) | LIVE);
    }
}

pub(super) fn require_live_resource(
    function: &str,
    line: usize,
    source: &str,
    nullable: bool,
    state: &AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> bool {
    let Some(pointer) = state.pointers.get(source) else {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: source.to_owned(),
            },
        });
        return false;
    };
    // Card W43-LIBC-RESULT-ALIAS: a derived pointer is not the live identity
    // an `Owned` position or an aggregate owner requires.
    let invalid = pointer.unknown
        || !pointer.derivation.is_identity()
        || (!nullable && (pointer.targets.is_empty() || pointer.may_be_null))
        || (!nullable
            && pointer
                .targets
                .iter()
                .any(|site| state.nullable_sites.contains(site)))
        || pointer.targets.iter().any(|site| {
            state.resources.get(site) != Some(&LIVE) || state.unresolved_effect_sites.contains(site)
        });
    if invalid {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: source.to_owned(),
            },
        });
    }
    !invalid
}

pub(super) fn report_unsupported_contract(
    function: &str,
    line: usize,
    called: &str,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::Unsupported {
            description: format!("arguments do not match resource contract for `{called}`"),
        },
    });
}

pub(super) fn finalize_replacement_success(state: &mut AbstractState, site: usize) {
    state.nullable_sites.remove(&site);
    if let Some(replaced) = state.conditional_replacements.remove(&site) {
        for old in replaced {
            let status = state.resources.get(&old).copied().unwrap_or(0);
            state.resources.insert(old, (status & !LIVE) | RELEASED);
            released_binding_route::mark_released(state, old);
        }
    }
}

pub(super) enum PointerRefinement {
    Refined,
    Infeasible,
    Unknown,
}

/// Card **SCALAR-ROUTE-EXIT-EDGE**: the refusal a loop header reports when the
/// value route called its exit edge infeasible and the edge was retained
/// anyway. It is `Unsupported`, so [`classify_diagnostics`] reads `Unknown` —
/// the fail-closed answer for a path whose absence the analyzer cannot prove.
pub(crate) const LOOP_EXIT_EDGE_RETAINED: &str =
    "loop exit edge retained: a modeled value cannot remove it";

/// Card **SCALAR-ROUTE-BACK-EDGE-UNDEFENDED**: the refusal a loop header
/// reports when the value route called its body/back edge infeasible and the
/// edge was retained because the condition variable is not proved
/// loop-invariant across the loop body.
pub(crate) const LOOP_BODY_EDGE_RETAINED: &str =
    "loop body edge retained: a modeled value cannot remove it";

/// The null edge of a decided null test: `site` does not exist on it. Its
/// status, nullability, replacement, collection and incoming aggregate edges
/// go, every sibling obligation is retained, and every alias that named it
/// loses it and may be null. Shared by [`refine_pointer_null`] and card
/// SUP07-REFUSED-TEST-ACCUSATION's rule 12e (`refused_test::settle_absent_edge`),
/// so the two cannot drift apart.
pub(super) fn remove_null_site(state: &mut AbstractState, site: usize) {
    state.resources.remove(&site);
    released_binding_route::remove_site(state, site);
    // Card REFCOUNT-RESOURCE-KIND: a null reference holds no reference.
    state.references.remove(&site);
    // Card U1 (§C04.14.2 nullable-result retention): a null result holds no
    // retained pointers on the `result == NULL` branch.
    retained_by_route::holder_released(state, site);
    // Card NEW-RECORD-CELL-GUARD-NOT-CHECKED (rule 38c): a null allocation
    // holds no record, so its cell protocol facts end on the null edge.
    state
        .cell_protocols
        .retain(|(root, _), _| *root != super::descriptor_cells_route::ProtocolRoot::Site(site));
    state.raw_record_sites.remove(&site);
    state.nullable_sites.remove(&site);
    state.conditional_replacements.remove(&site);
    // Card W43-INDEXED-RESOURCE-COLLECTIONS: a null array has no elements.
    state
        .collections
        .remove(&crate::indexed_collection::CollectionOwner::HeapSite(site));
    // Card CUSTODY-BREAKAGE-HELPER-ADOPTION: a null result holds no outgoing
    // aggregate edges either, so any adopted/contained actual stays with the
    // caller on the `result == NULL` branch.
    state.contained.remove(&site);
    state.field_links.remove(&site);
    state.partial_links.remove(&site);
    // The null alternative has no child at this site. Remove precisely
    // its incoming aggregate edges, retaining every sibling obligation.
    state.contained.retain(|_, children| {
        children.remove(&site);
        !children.is_empty()
    });
    state.field_links.retain(|_, fields| {
        fields.retain(|_, children| {
            children.remove(&site);
            !children.is_empty()
        });
        !fields.is_empty()
    });
    state.partial_links.retain(|_, fields| {
        fields.retain(|_, children| {
            children.remove(&site);
            !children.is_empty()
        });
        !fields.is_empty()
    });
    for alias in state.pointers.values_mut() {
        if alias.targets.remove(&site) {
            alias.may_be_null = true;
        }
    }
}

pub(super) fn refine_pointer_null(
    state: &mut AbstractState,
    source: &str,
    assume_null: bool,
) -> PointerRefinement {
    let Some(pointer) = state.pointers.get(source).cloned() else {
        // The reduced importer has no scalar type environment. An untracked
        // identifier may be an ordinary integer condition, so leave `pointers`
        // alone, while recording the guard fact for §C04.24 arena-conditional
        // nullness dispatch.
        if assume_null {
            state.guarded_nonnull.remove(source);
            state.guarded_null.insert(source.to_owned());
        } else {
            state.guarded_null.remove(source);
            state.guarded_nonnull.insert(source.to_owned());
            null_join_route::narrow_correlated(state, source);
        }
        resolve_ptr_nullness_handoffs(state, source, None, assume_null);
        return PointerRefinement::Refined;
    };
    state.guarded_nonnull.remove(source);
    state.guarded_null.remove(source);
    // Card W43-LIBC-RESULT-ALIAS. A derived pointer's nullness says nothing
    // about its base: `strchr` returns NULL for a live base, and a null base is
    // outside every declared derived result. Narrow the derived binding alone
    // and keep every site and every other alias exactly as they were. Both
    // edges stay feasible. A binding that is derived on only some paths keeps
    // the identity refusal, because on the others a null test *would* decide
    // the site.
    match pointer.derivation {
        Derivation::Identity => {}
        Derivation::Derived { .. } => {
            let narrowed = state.pointers.get_mut(source).expect("existing binding");
            if assume_null {
                narrowed.targets.clear();
                narrowed.unknown = false;
                narrowed.may_be_null = true;
            } else {
                narrowed.may_be_null = false;
            }
            resolve_ptr_nullness_handoffs(state, source, None, assume_null);
            return PointerRefinement::Refined;
        }
        Derivation::Mixed => return PointerRefinement::Unknown,
    }
    if pointer.unknown || pointer.targets.len() > 1 {
        // Nullness is independent of identity. A guard narrows its own
        // binding, never another alias or a resource's existence. Keep the
        // identity refusal and every obligation on both edges.
        //
        // Card SUP07-REFUSED-TEST-ACCUSATION: a site the tested name is tied
        // to is settled on the null edge by rule 12e in the work list
        // (`refused_test::settle_absent_edge`), never here: this refinement
        // has no provenance, and withholding every nullable site the binding
        // may denote (MONKEY-VHOST-PROPERTY-CUSTODY's interim rule, replaced)
        // also withdrew accusations established on other paths.
        let narrowed = state.pointers.get_mut(source).expect("existing binding");
        if assume_null {
            narrowed.targets.clear();
            narrowed.unknown = false;
            narrowed.may_be_null = true;
        } else {
            narrowed.may_be_null = false;
            if pointer.targets.is_empty() && pointer.derivation.is_identity() {
                null_join_route::narrow_correlated(state, source);
            }
        }
        return PointerRefinement::Unknown;
    }
    let Some(site) = pointer.targets.iter().next().copied() else {
        return if assume_null {
            resolve_ptr_nullness_handoffs(state, source, None, true);
            PointerRefinement::Refined
        } else {
            PointerRefinement::Infeasible
        };
    };
    if !pointer.may_be_null && !state.nullable_sites.contains(&site) {
        return if assume_null {
            PointerRefinement::Infeasible
        } else {
            resolve_ptr_nullness_handoffs(state, source, Some(site), false);
            PointerRefinement::Refined
        };
    }
    if assume_null {
        remove_null_site(state, site);
        resolve_ptr_nullness_handoffs(state, source, Some(site), true);
    } else {
        finalize_replacement_success(state, site);
        released_binding_route::refine_non_null(state, source, site);
        resolve_ptr_nullness_handoffs(state, source, Some(site), false);
        for alias in state.pointers.values_mut() {
            // Card W43-LIBC-RESULT-ALIAS: a non-null base does not make a
            // pointer derived from it non-null.
            if alias.targets.contains(&site) && alias.derivation.is_identity() {
                alias.may_be_null = false;
            }
        }
    }
    PointerRefinement::Refined
}

pub(super) fn acquisition_line(acquisition_lines: &BTreeMap<usize, usize>, site: usize) -> usize {
    // Card CG04-LOOP-SITE-GENERATIONS: every generation of a site was acquired
    // at its line.
    acquisition_lines
        .get(&crate::loop_generations::base(site))
        .copied()
        .unwrap_or(0)
}

pub(super) fn report_leaks(
    line: usize,
    state: &AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    // Caller-owned parameter resources are discharged by the caller; a live
    // formal at exit is the interface, not a leak.
    exempt: &BTreeSet<usize>,
    deferred: &mut loop_reacquisition_leak_route::Deferred,
    held: &mut settled_leak_route::Held,
    node: usize,
) {
    for (&site, &status) in &state.resources {
        // Card REFCOUNT-RESOURCE-KIND (rule 13b): a reference family's
        // balance is `reference_route::report_exit`'s.
        if status & LIVE != 0
            && !exempt.contains(&site)
            && !state.unresolved_effect_sites.contains(&site)
            && !state.references.contains_key(&site)
            // Card R130-CFL-ARENA-EXT (rule 111 (1)): a block an arena keeps
            // on the decided arena arm owes nothing.
            && !super::owned_unless::leak_exempt(state, site)
            // Card U12 (§C04.14.3 / §C04.28): a site whose conditional handoff
            // is still pending (`result` untested) is refused `Unknown` by
            // `report_ptr_handoff_exit`, not falsely accused as `Leak`.
            && !state.pending_ptr_handoffs.iter().any(|h| h.param_site == site)
            // Card U15 / Y1 (§C04.25.2 / §C04.31): a site whose conditional
            // release is still pending (`result` untested) is refused `Unknown`
            // by `report_conditional_release_exit`, not falsely accused as
            // `Leak`.
            && !state
                .pending_conditional_releases
                .iter()
                .any(|r| r.param_site == site)
        {
            // Card LOOP-REACQUISITION-LEAK-ACCUSATION (rule 42): an earlier
            // generation's report waits for the settled refusal.
            if loop_reacquisition_leak_route::Deferred::defers(site) {
                deferred.defer(line, acquisition_line(acquisition_lines, site), site);
                continue;
            }
            // Card NULLABLE-GUARDED-RELEASE (rule 74c): held until the
            // settled exit decides it.
            held.hold(line, acquisition_line(acquisition_lines, site), site, node);
        }
    }
}

/// Abstract custody state of a frame-allocated container's interior owned
/// pointer member (`QCore.FrameInteriorCustody`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InteriorState {
    Inactive,
    Live { acquisition_line: usize },
    MovedOut,
    Fault,
}

impl InteriorState {
    fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Fault, _) | (_, Self::Fault) => Self::Fault,
            (
                Self::Live {
                    acquisition_line: a,
                },
                Self::Live {
                    acquisition_line: b,
                },
            ) => Self::Live {
                acquisition_line: a.min(b),
            },
            (Self::Live { acquisition_line }, _) | (_, Self::Live { acquisition_line }) => {
                Self::Live { acquisition_line }
            }
            (Self::MovedOut, _) | (_, Self::MovedOut) => Self::MovedOut,
            (Self::Inactive, Self::Inactive) => Self::Inactive,
        }
    }
}

fn apply_interior_init(
    function: &str,
    line: usize,
    container: &str,
    member: &str,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let key = (container.to_owned(), member.to_owned());
    if let Some(InteriorState::Live { acquisition_line }) =
        state.interior_limited.get(&key).copied()
    {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Leak { acquisition_line },
        });
    }
    state.interior_limited.insert(key, InteriorState::Inactive);
}

pub(super) fn apply_interior_write(
    function: &str,
    line: usize,
    container: &str,
    member: &str,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let key = (container.to_owned(), member.to_owned());
    let next = match state.interior_limited.get(&key).copied() {
        None | Some(InteriorState::Inactive) => InteriorState::Live {
            acquisition_line: line,
        },
        Some(InteriorState::Live { acquisition_line }) => InteriorState::Live { acquisition_line },
        Some(InteriorState::MovedOut | InteriorState::Fault) => {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::UseAfterRelease {
                    acquisition_line: line,
                },
            });
            InteriorState::Fault
        }
    };
    state.interior_limited.insert(key, next);
}

fn apply_interior_release(
    function: &str,
    line: usize,
    container: &str,
    member: &str,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let key = (container.to_owned(), member.to_owned());
    if state.retracted_interior.contains(&key) {
        state.interior_limited.insert(key, InteriorState::Inactive);
        state.unmodeled = true;
        return;
    }
    let next = match state.interior_limited.get(&key).copied() {
        None | Some(InteriorState::Inactive | InteriorState::Live { .. }) => {
            InteriorState::Inactive
        }
        Some(InteriorState::MovedOut | InteriorState::Fault) => {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::DoubleRelease {
                    acquisition_line: line,
                },
            });
            InteriorState::Fault
        }
    };
    state.interior_limited.insert(key, next);
}

/// Card U5 (§C04.26, `QCore.MemberSlotOutParam`): clear tracked member-slot
/// custody for `obj_key` when `obj` is destroyed (`destroyObj`).
fn clear_member_slots_for_key(state: &mut AbstractState, obj_key: &str) {
    state.member_slot_states.retain(|(k, _), _| k != obj_key);
    state.member_slot_acq_lines.retain(|(k, _), _| k != obj_key);
}

/// Card U5 (§C04.26, `QCore.MemberSlotOutParam`): clear tracked member-slot
/// custody for all heap sites targeted by `pointer_name` on release.
fn clear_member_slots_for_pointer(state: &mut AbstractState, pointer_name: &str) {
    let Some(targets) = state
        .pointers
        .get(pointer_name)
        .map(|ptr| ptr.targets.clone())
    else {
        return;
    };
    for site in targets {
        let key = format!("site:{site}");
        clear_member_slots_for_key(state, &key);
    }
}

/// Card U5 (§C04.26, `QCore.MemberSlotOutParam`): evaluate and apply all
/// `resource_member_out(p, field, nullable|nonnull)` clauses of a call via
/// [`crate::member_slot_out::evaluate_member_slot_out`].
fn apply_member_slot_outs(
    function: &str,
    line: usize,
    arguments: &[Option<String>],
    effects: &[qcore_schemas::contract::MemberSlotOutEffect],
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    use crate::member_slot_out::{
        MemberOutOutcome, MemberSlotState, ObjState, evaluate_member_slot_out,
    };

    for effect in effects {
        let actual = arguments.get(effect.parameter).and_then(Option::as_deref);
        let (obj_state, obj_key, released_acq_line) = match actual {
            Some(arg) if arg.starts_with('&') => {
                let target = &arg[1..];
                if state.pointers.contains_key(target) {
                    (ObjState::Unknown, None, None)
                } else {
                    (ObjState::Live, Some(arg.to_owned()), None)
                }
            }
            Some(name) => match state.pointers.get(name) {
                None => (ObjState::Unknown, None, None),
                Some(ptr) if ptr.unknown || ptr.targets.is_empty() => {
                    (ObjState::Unknown, None, None)
                }
                Some(ptr) if ptr.targets.len() == 1 => {
                    let site = *ptr.targets.iter().next().expect("single target");
                    let status = state.resources.get(&site).copied().unwrap_or(0);
                    if status & LIVE == 0 && status & RELEASED != 0 {
                        (
                            ObjState::Released,
                            Some(format!("site:{site}")),
                            acquisition_lines.get(&site).copied(),
                        )
                    } else if status & LIVE != 0 && status & RELEASED == 0 && !ptr.may_be_null {
                        (ObjState::Live, Some(format!("site:{site}")), None)
                    } else {
                        (ObjState::Unknown, None, None)
                    }
                }
                Some(ptr) => {
                    let all_released = ptr.targets.iter().all(|site| {
                        let status = state.resources.get(site).copied().unwrap_or(0);
                        status & LIVE == 0 && status & RELEASED != 0
                    });
                    if all_released {
                        let acq = ptr
                            .targets
                            .iter()
                            .find_map(|site| acquisition_lines.get(site).copied());
                        (ObjState::Released, None, acq)
                    } else {
                        (ObjState::Unknown, None, None)
                    }
                }
            },
            None => (ObjState::Unknown, None, None),
        };

        let field_state = match (obj_state, &obj_key) {
            (ObjState::Live, Some(key)) => state
                .member_slot_states
                .get(&(key.clone(), effect.field.clone()))
                .copied()
                .unwrap_or(MemberSlotState::Uninit),
            _ => MemberSlotState::Unknown,
        };

        let outcome = evaluate_member_slot_out(obj_state, field_state);
        match outcome {
            MemberOutOutcome::TransferToObj => {
                if let Some(key) = obj_key {
                    let slot_key = (key, effect.field.clone());
                    let next_state = if effect.nullable {
                        // Nullable write may have stored either a fresh owned
                        // allocation or NULL; a second unguarded write must
                        // refuse fail-closed as `FieldStateUnknown`.
                        MemberSlotState::Unknown
                    } else {
                        MemberSlotState::Owned
                    };
                    state
                        .member_slot_states
                        .insert(slot_key.clone(), next_state);
                    state.member_slot_acq_lines.insert(slot_key, line);
                }
            }
            MemberOutOutcome::OverwriteLeak => {
                let acquisition_line = obj_key
                    .as_ref()
                    .and_then(|key| {
                        state
                            .member_slot_acq_lines
                            .get(&(key.clone(), effect.field.clone()))
                            .copied()
                    })
                    .unwrap_or(line);
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Leak { acquisition_line },
                });
            }
            MemberOutOutcome::UseAfterRelease => {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UseAfterRelease {
                        acquisition_line: released_acq_line.unwrap_or(line),
                    },
                });
            }
            MemberOutOutcome::FieldStateUnknown => {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "{}: prior state of member slot `{}` is unknown",
                            outcome
                                .refusal_code()
                                .unwrap_or("member-slot-state-unknown"),
                            effect.field
                        ),
                    },
                });
            }
            MemberOutOutcome::ObjLivenessUnknown => {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "{}: owning object liveness for member slot `{}` is unknown",
                            outcome
                                .refusal_code()
                                .unwrap_or("member-slot-obj-liveness-unknown"),
                            effect.field
                        ),
                    },
                });
            }
        }
    }
}

fn report_interior_exit(
    function: &str,
    line: usize,
    state: &AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for (key, &interior) in &state.interior_limited {
        if state.unresolved_interior.contains(key) {
            continue;
        }
        if let InteriorState::Live { acquisition_line } = interior {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::Leak { acquisition_line },
            });
        }
    }
}

/// Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`): snapshot each
/// `resource_consumed_on_nonnull_result(p, nullable|nonnull)` parameter's entry
/// state before `contract.result` mutates `destination`. Immediate call-site
/// outcomes (`Released`, `NullPtr`, `Unknown`) are discharged here via
/// `decide_handoff`; `LiveOwned` sites are returned for post-result correlation.
#[allow(clippy::too_many_arguments)]
fn snapshot_and_check_ptr_nullness_handoffs(
    function: &str,
    line: usize,
    called: &str,
    arguments: &[Option<String>],
    effects: &[qcore_schemas::contract::PtrNullnessHandoffEffect],
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> Vec<(qcore_schemas::contract::PtrNullnessHandoffEffect, usize)> {
    use qcore_contract::ptr_nullness_handoff::{
        HandoffOutcome, Nullability, ParamState, ResultNullness, decide_handoff,
    };

    let mut live_owned = Vec::new();
    for effect in effects {
        let nullability = if effect.nullable {
            Nullability::Nullable
        } else {
            Nullability::Nonnull
        };
        let arg = arguments.get(effect.param_index).and_then(Option::as_deref);
        let (param_state, param_site, released_acq, param_ptr) = match arg {
            None => (ParamState::Unknown, None, None, None),
            Some("0") => (ParamState::NullPtr, None, None, None),
            Some(source) if source.starts_with('&') => (ParamState::Unknown, None, None, None),
            Some(source) => {
                if let Some(ptr) = state.pointers.get(source).cloned() {
                    if !ptr.derivation.is_identity() || ptr.unknown {
                        (ParamState::Unknown, None, None, Some(ptr))
                    } else if ptr.targets.is_empty() {
                        if ptr.may_be_null {
                            (ParamState::NullPtr, None, None, Some(ptr))
                        } else {
                            (ParamState::Unknown, None, None, Some(ptr))
                        }
                    } else if ptr.targets.len() == 1 {
                        let site = *ptr.targets.first().expect("single target");
                        let status = state.resources.get(&site).copied().unwrap_or(0);
                        if status & LIVE == 0 && status & RELEASED != 0 {
                            (
                                ParamState::Released,
                                None,
                                Some(acquisition_line(acquisition_lines, site)),
                                Some(ptr),
                            )
                        } else if status == LIVE
                            && !ptr.may_be_null
                            && !state.nullable_sites.contains(&site)
                            && !state.unresolved_effect_sites.contains(&site)
                            && !state.arena_borrowed.contains_key(source)
                        {
                            (ParamState::LiveOwned, Some(site), None, Some(ptr))
                        } else {
                            (ParamState::Unknown, None, None, Some(ptr))
                        }
                    } else {
                        let all_released = ptr.targets.iter().all(|site| {
                            let status = state.resources.get(site).copied().unwrap_or(0);
                            status & LIVE == 0 && status & RELEASED != 0
                        });
                        if all_released {
                            let acq = ptr
                                .targets
                                .iter()
                                .next()
                                .map(|site| acquisition_line(acquisition_lines, *site));
                            (ParamState::Released, None, acq, Some(ptr))
                        } else {
                            (ParamState::Unknown, None, None, Some(ptr))
                        }
                    }
                } else if state.guarded_null.contains(source) {
                    (ParamState::NullPtr, None, None, None)
                } else {
                    (ParamState::Unknown, None, None, None)
                }
            }
        };

        match param_state {
            ParamState::LiveOwned => {
                if let Some(site) = param_site {
                    live_owned.push((*effect, site));
                }
            }
            ParamState::Released => {
                debug_assert_eq!(
                    decide_handoff(nullability, ResultNullness::Untested, ParamState::Released),
                    HandoffOutcome::UnsafePrecondition
                );
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UseAfterRelease {
                        acquisition_line: released_acq.unwrap_or(line),
                    },
                });
            }
            ParamState::NullPtr => {
                match decide_handoff(nullability, ResultNullness::Untested, ParamState::NullPtr) {
                    HandoffOutcome::NoOp => {}
                    HandoffOutcome::UnsafePrecondition => {
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::CustodyConflict {
                                acquisition_line: line,
                            },
                        });
                    }
                    _ => {}
                }
            }
            ParamState::Unknown => {
                debug_assert_eq!(
                    decide_handoff(nullability, ResultNullness::Untested, ParamState::Unknown),
                    HandoffOutcome::RefuseUnknown
                );
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "ptr-nullness-handoff-param-unknown: argument {} to `{called}` has unknown ownership or liveness",
                            effect.param_index
                        ),
                    },
                });
                state.unmodeled = true;
                if let Some(ptr) = param_ptr {
                    mark_unresolved_effect(state, &ptr);
                }
            }
        }
    }
    live_owned
}

/// Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`): after
/// `contract.result` has bound `destination`, either immediately consume each
/// `LiveOwned` parameter (when the return mode is guaranteed non-null) or
/// record a `PendingPtrHandoff` correlated with `destination` / `result_site`.
#[allow(clippy::too_many_arguments)]
fn finalize_ptr_nullness_handoffs(
    function: &str,
    line: usize,
    called: &str,
    destination: Option<&str>,
    result_mode: ResourceReturnMode,
    live_owned: &[(qcore_schemas::contract::PtrNullnessHandoffEffect, usize)],
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    use qcore_contract::ptr_nullness_handoff::{
        HandoffOutcome, Nullability, ParamState, ResultNullness, decide_handoff,
    };

    let guaranteed_nonnull = matches!(
        result_mode,
        ResourceReturnMode::Owned { nullable: false }
            | ResourceReturnMode::Derived {
                nullable: false,
                ..
            }
            | ResourceReturnMode::ArenaOrOwned {
                nullable: false,
                ..
            }
    );
    let result_site = destination.and_then(|dest| {
        let ptr = state.pointers.get(dest)?;
        if ptr.derivation.is_identity() && ptr.targets.len() == 1 {
            ptr.targets.first().copied()
        } else {
            None
        }
    });

    for &(effect, param_site) in live_owned {
        let nullability = if effect.nullable {
            Nullability::Nullable
        } else {
            Nullability::Nonnull
        };
        if guaranteed_nonnull {
            debug_assert_eq!(
                decide_handoff(
                    nullability,
                    ResultNullness::ProvedNonNull,
                    ParamState::LiveOwned
                ),
                HandoffOutcome::ConsumedByResult
            );
            let status = state.resources.get(&param_site).copied().unwrap_or(0);
            state
                .resources
                .insert(param_site, (status & !LIVE) | RELEASED);
            released_binding_route::mark_released(state, param_site);
        } else if let Some(dest) = destination {
            state.pending_ptr_handoffs.insert(PendingPtrHandoff {
                result_var: dest.to_owned(),
                result_site,
                param_site,
                call_line: line,
                called: called.to_owned(),
            });
        } else {
            debug_assert_eq!(
                decide_handoff(nullability, ResultNullness::Untested, ParamState::LiveOwned),
                HandoffOutcome::RefuseUnknown
            );
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: format!(
                        "ptr-nullness-handoff-result-untested: return value of `{called}` is discarded while ownership handoff is pending"
                    ),
                },
            });
            state.unmodeled = true;
            state.unresolved_effect_sites.insert(param_site);
        }
    }
}

/// Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`): resolve any
/// pending handoff correlated with `source` or `matched_site` when a branch
/// proves `result == NULL` (`assume_null == true`) or `result != NULL`
/// (`assume_null == false`).
fn resolve_ptr_nullness_handoffs(
    state: &mut AbstractState,
    source: &str,
    matched_site: Option<usize>,
    assume_null: bool,
) {
    if state.pending_ptr_handoffs.is_empty() {
        return;
    }
    use qcore_contract::ptr_nullness_handoff::{
        HandoffOutcome, Nullability, ParamState, ResultNullness, decide_handoff,
    };

    let resolved_keys: BTreeSet<(usize, usize)> = state
        .pending_ptr_handoffs
        .iter()
        .filter(|handoff| {
            (!handoff.result_var.is_empty() && handoff.result_var == source)
                || (matched_site.is_some() && handoff.result_site == matched_site)
        })
        .map(|handoff| (handoff.param_site, handoff.call_line))
        .collect();
    if resolved_keys.is_empty() {
        return;
    }
    state
        .pending_ptr_handoffs
        .retain(|handoff| !resolved_keys.contains(&(handoff.param_site, handoff.call_line)));

    let result_nullness = if assume_null {
        ResultNullness::ProvedNull
    } else {
        ResultNullness::ProvedNonNull
    };
    for (param_site, _call_line) in resolved_keys {
        match decide_handoff(Nullability::Nonnull, result_nullness, ParamState::LiveOwned) {
            HandoffOutcome::ConsumedByResult => {
                let status = state.resources.get(&param_site).copied().unwrap_or(0);
                state
                    .resources
                    .insert(param_site, (status & !LIVE) | RELEASED);
                released_binding_route::mark_released(state, param_site);
            }
            HandoffOutcome::StillCallerOwned => {
                // `param_site` remains `LIVE` and caller-owned.
            }
            _ => {}
        }
    }
}

/// Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`): fail closed
/// (`Unknown`) at exit for any conditional handoff whose pointer return value
/// was never tested for nullness.
fn report_ptr_handoff_exit(
    function: &str,
    line: usize,
    state: &AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for handoff in &state.pending_ptr_handoffs {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: format!(
                    "ptr-nullness-handoff-result-untested: result of `{}` (line {}) was not tested for NULL before exit",
                    handoff.called, handoff.call_line
                ),
            },
        });
    }
}

/// Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`): resolve any
/// pending callback-return out-parameter allocation correlated with `source`
/// when a return-code branch proves `edge_rel`.
fn resolve_callback_return_outs(
    state: &mut AbstractState,
    source: &str,
    edge_rel: qcore_schemas::relational_post::ReturnRelation,
) -> bool {
    if state.pending_callback_return_outs.is_empty() {
        return false;
    }
    use qcore_contract::callback_return_out::{
        CallbackMemberState, CallbackReturnOutDecision, ReturnBranchState,
        resolve_callback_return_out,
    };

    let matching: Vec<PendingCallbackReturnOut> = state
        .pending_callback_return_outs
        .iter()
        .filter(|entry| !entry.result_var.is_empty() && entry.result_var == source)
        .cloned()
        .collect();
    if matching.is_empty() {
        return false;
    }

    let mut resolved_any = false;
    for entry in matching {
        let meets_success = edge_rel.meets(entry.return_relation);
        let meets_failure = edge_rel.meets(entry.return_relation.negated());
        let ret_state = match (meets_success, meets_failure) {
            (true, false) => ReturnBranchState::MatchesSuccess,
            (false, true) => ReturnBranchState::MatchesFailure,
            _ => ReturnBranchState::Untested,
        };
        match resolve_callback_return_out(
            entry.out_param,
            CallbackMemberState::ProvedInert,
            ret_state,
            entry.nullable,
        ) {
            CallbackReturnOutDecision::OutOwned { nullable, .. } => {
                state.pending_callback_return_outs.remove(&entry);
                create_resource(state, &entry.out_slot, entry.site, nullable);
                resolved_any = true;
            }
            CallbackReturnOutDecision::OutUnwritten { .. } => {
                state.pending_callback_return_outs.remove(&entry);
                resolved_any = true;
            }
            CallbackReturnOutDecision::RefuseUnknown
            | CallbackReturnOutDecision::UnsafeCallback => {
                // Keep pending so exit refuses fail-closed as `Unknown`.
            }
        }
    }
    resolved_any
}

/// Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`): fail closed
/// (`Unknown`) at exit for any conditional out-parameter allocation whose
/// return code was never decided on a matching success or failure branch.
fn report_callback_return_out_exit(
    function: &str,
    line: usize,
    state: &AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for pending in &state.pending_callback_return_outs {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: format!(
                    "callback-return-out-result-untested: return value of `{}` (line {}) was not tested against `{}` before exit",
                    pending.called,
                    pending.call_line,
                    pending.return_relation.op.spelling()
                ),
            },
        });
    }
}

/// Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`): snapshot
/// each `resource_released_on_return(p, op, val, nullable|nonnull)` parameter's
/// entry state before `contract.result` mutates `destination`. Immediate
/// call-site outcomes (`Released`, `NullPtr`, `Unknown`) are discharged here
/// via `decide_release`; `LiveOwned` sites are returned for post-result
/// correlation.
#[allow(clippy::too_many_arguments)]
fn snapshot_and_check_conditional_releases(
    function: &str,
    line: usize,
    called: &str,
    arguments: &[Option<String>],
    effects: &[qcore_schemas::contract::ConditionalReleaseEffect],
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> Vec<(qcore_schemas::contract::ConditionalReleaseEffect, usize)> {
    use qcore_contract::conditional_release::{
        Nullability, ParamState, ReleaseOutcome, ReturnKnowledge, decide_release,
    };

    let mut live_owned = Vec::new();
    for effect in effects {
        let nullability = if effect.nullable {
            Nullability::Nullable
        } else {
            Nullability::Nonnull
        };
        let arg = arguments.get(effect.param_index).and_then(Option::as_deref);
        let (param_state, param_site, released_acq, param_ptr) = match arg {
            None => (ParamState::Unknown, None, None, None),
            Some("0") => (ParamState::NullPtr, None, None, None),
            Some(source) if source.starts_with('&') => (ParamState::Unknown, None, None, None),
            Some(source) => {
                if let Some(ptr) = state.pointers.get(source).cloned() {
                    if !ptr.derivation.is_identity() || ptr.unknown {
                        (ParamState::Unknown, None, None, Some(ptr))
                    } else if ptr.targets.is_empty() {
                        if ptr.may_be_null {
                            (ParamState::NullPtr, None, None, Some(ptr))
                        } else {
                            (ParamState::Unknown, None, None, Some(ptr))
                        }
                    } else if ptr.targets.len() == 1 {
                        let site = *ptr.targets.first().expect("single target");
                        let status = state.resources.get(&site).copied().unwrap_or(0);
                        if status & LIVE == 0 && status & RELEASED != 0 {
                            (
                                ParamState::Released,
                                None,
                                Some(acquisition_line(acquisition_lines, site)),
                                Some(ptr),
                            )
                        } else if status == LIVE
                            && !ptr.may_be_null
                            && !state.nullable_sites.contains(&site)
                            && !state.unresolved_effect_sites.contains(&site)
                            && !state.arena_borrowed.contains_key(source)
                            && !state
                                .pending_conditional_releases
                                .iter()
                                .any(|r| r.param_site == site)
                        {
                            (ParamState::LiveOwned, Some(site), None, Some(ptr))
                        } else {
                            (ParamState::Unknown, None, None, Some(ptr))
                        }
                    } else {
                        let all_released = ptr.targets.iter().all(|site| {
                            let status = state.resources.get(site).copied().unwrap_or(0);
                            status & LIVE == 0 && status & RELEASED != 0
                        });
                        if all_released {
                            let acq = ptr
                                .targets
                                .iter()
                                .next()
                                .map(|site| acquisition_line(acquisition_lines, *site));
                            (ParamState::Released, None, acq, Some(ptr))
                        } else {
                            (ParamState::Unknown, None, None, Some(ptr))
                        }
                    }
                } else if state.guarded_null.contains(source) {
                    (ParamState::NullPtr, None, None, None)
                } else {
                    (ParamState::Unknown, None, None, None)
                }
            }
        };

        match param_state {
            ParamState::LiveOwned => {
                if let Some(site) = param_site {
                    live_owned.push((*effect, site));
                }
            }
            ParamState::Released => {
                debug_assert_eq!(
                    decide_release(nullability, ReturnKnowledge::Untested, ParamState::Released),
                    ReleaseOutcome::UnsafeViolation
                );
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::DoubleRelease {
                        acquisition_line: released_acq.unwrap_or(line),
                    },
                });
            }
            ParamState::NullPtr => {
                match decide_release(nullability, ReturnKnowledge::Untested, ParamState::NullPtr) {
                    ReleaseOutcome::NoOp => {}
                    ReleaseOutcome::UnsafeViolation => {
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::CustodyConflict {
                                acquisition_line: line,
                            },
                        });
                    }
                    _ => {}
                }
            }
            ParamState::Unknown => {
                debug_assert_eq!(
                    decide_release(nullability, ReturnKnowledge::Untested, ParamState::Unknown),
                    ReleaseOutcome::RefuseUnknown
                );
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "conditional-release-param-unknown: argument {} to `{called}` has unknown ownership or liveness",
                            effect.param_index
                        ),
                    },
                });
                state.unmodeled = true;
                if let Some(ptr) = param_ptr {
                    mark_unresolved_effect(state, &ptr);
                }
            }
        }
    }
    live_owned
}

/// Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`): after
/// `contract.result` has cleared/bound `destination`, record a
/// `PendingConditionalRelease` correlated with `destination`, or fail closed
/// immediately (`Unknown`) when the return value is discarded.
#[allow(clippy::too_many_arguments)]
fn finalize_conditional_releases(
    function: &str,
    line: usize,
    called: &str,
    destination: Option<&str>,
    live_owned: &[(qcore_schemas::contract::ConditionalReleaseEffect, usize)],
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    use qcore_contract::conditional_release::{
        Nullability, ParamState, ReleaseOutcome, ReturnKnowledge, decide_release,
    };

    for &(effect, param_site) in live_owned {
        let nullability = if effect.nullable {
            Nullability::Nullable
        } else {
            Nullability::Nonnull
        };
        if let Some(dest) = destination {
            state
                .pending_conditional_releases
                .insert(PendingConditionalRelease {
                    result_var: dest.to_owned(),
                    param_site,
                    return_relation: effect.return_relation,
                    nullable: effect.nullable,
                    call_line: line,
                    called: called.to_owned(),
                });
        } else {
            debug_assert_eq!(
                decide_release(
                    nullability,
                    ReturnKnowledge::Untested,
                    ParamState::LiveOwned
                ),
                ReleaseOutcome::RefuseUnknown
            );
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: format!(
                        "conditional-release-result-untested: return value of `{called}` is discarded while conditional release is pending"
                    ),
                },
            });
            state.unmodeled = true;
            state.unresolved_effect_sites.insert(param_site);
        }
    }
}

/// Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`): resolve any
/// pending conditional release correlated with `source` when a return-code
/// branch proves `edge_rel`.
fn resolve_conditional_releases(
    state: &mut AbstractState,
    source: &str,
    edge_rel: qcore_schemas::relational_post::ReturnRelation,
) -> bool {
    if state.pending_conditional_releases.is_empty() {
        return false;
    }
    use qcore_contract::conditional_release::{
        Nullability, ParamState, ReleaseOutcome, ReturnKnowledge, decide_release,
    };

    let matching: Vec<PendingConditionalRelease> = state
        .pending_conditional_releases
        .iter()
        .filter(|entry| !entry.result_var.is_empty() && entry.result_var == source)
        .cloned()
        .collect();
    if matching.is_empty() {
        return false;
    }

    let mut resolved_any = false;
    for entry in matching {
        let meets_release = edge_rel.meets(entry.return_relation);
        let meets_keep = edge_rel.meets(entry.return_relation.negated());
        let return_knowledge = match (meets_release, meets_keep) {
            (true, false) => ReturnKnowledge::MatchesRelease,
            (false, true) => ReturnKnowledge::NegatesRelease,
            _ => ReturnKnowledge::Untested,
        };
        let nullability = if entry.nullable {
            Nullability::Nullable
        } else {
            Nullability::Nonnull
        };
        match decide_release(nullability, return_knowledge, ParamState::LiveOwned) {
            ReleaseOutcome::Released => {
                state.pending_conditional_releases.remove(&entry);
                let status = state.resources.get(&entry.param_site).copied().unwrap_or(0);
                state
                    .resources
                    .insert(entry.param_site, (status & !LIVE) | RELEASED);
                released_binding_route::mark_released(state, entry.param_site);
                resolved_any = true;
            }
            ReleaseOutcome::StillOwned => {
                state.pending_conditional_releases.remove(&entry);
                // `entry.param_site` remains `LIVE` and caller-owned.
                resolved_any = true;
            }
            ReleaseOutcome::RefuseUnknown
            | ReleaseOutcome::NoOp
            | ReleaseOutcome::UnsafeViolation => {
                // Keep pending so exit refuses fail-closed as `Unknown`.
            }
        }
    }
    resolved_any
}

/// Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`): fail closed
/// (`Unknown`) at exit for any conditional release whose integer return value
/// was never decided on a matching release or keep branch.
fn report_conditional_release_exit(
    function: &str,
    line: usize,
    state: &AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for pending in &state.pending_conditional_releases {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: format!(
                    "conditional-release-result-untested: return value of `{}` (line {}) was not tested against `{}` before exit",
                    pending.called,
                    pending.call_line,
                    pending.return_relation.op.spelling()
                ),
            },
        });
    }
}

/// Snapshot of scalar-flag state before transferring a node, so newly acquired
/// heap sites and frame-interior entries record the exact flags guaranteed to
/// hold when they became live.
pub(super) struct BeforeScalarFlags {
    nonzero: BTreeSet<String>,
    const_one: BTreeSet<String>,
    live_interiors: BTreeSet<(String, String)>,
}

impl BeforeScalarFlags {
    pub(super) fn capture(state: &AbstractState) -> Self {
        Self {
            nonzero: state.nonzero_scalars.clone(),
            const_one: state.const_one_scalars.clone(),
            live_interiors: state
                .interior_limited
                .iter()
                .filter(|&(_, v)| matches!(v, InteriorState::Live { .. }))
                .map(|(k, _)| k.clone())
                .collect(),
        }
    }
}

/// Update `nonzero_scalars`, `const_one_scalars`, `site_nonzero_flags`, and
/// `interior_{nonzero,const_one}_flags` after transferring `node`.
///
/// Invariant: if `flag ∈ state.site_nonzero_flags[site]`, then on every
/// concrete path reaching this node where `site` is live, `flag != 0`
/// (and likewise `flag == 1` for `interior_const_one_flags`).
pub(super) fn update_nonzero_scalar_flags(
    node_id: LegacyNodeId,
    node: &LegacyCfgNode,
    nonzero_scalar_writes: &BTreeMap<LegacyNodeId, (String, bool)>,
    before: &BeforeScalarFlags,
    output: &mut AbstractState,
) {
    let nonzero_dest = nonzero_scalar_writes
        .get(&node_id)
        .map(|(name, is_one)| (name.as_str(), *is_one));

    // Any write to a scalar that is NOT a known non-zero constant invalidates
    // that scalar in both `nonzero_scalars` and every correlated flag set.
    for name in rebound_names(&node.instruction) {
        if nonzero_dest.map(|(n, _)| n) != Some(name) {
            output.nonzero_scalars.remove(name);
            output.const_one_scalars.remove(name);
            for flags in output.site_nonzero_flags.values_mut() {
                flags.remove(name);
            }
            for flags in output.interior_nonzero_flags.values_mut() {
                flags.remove(name);
            }
            for flags in output.interior_const_one_flags.values_mut() {
                flags.remove(name);
            }
        } else if nonzero_dest.is_some_and(|(_, is_one)| !is_one) {
            output.const_one_scalars.remove(name);
            for flags in output.interior_const_one_flags.values_mut() {
                flags.remove(name);
            }
        }
    }
    if let LegacyInstruction::Unknown { writes, .. } = &node.instruction {
        output.nonzero_scalars.retain(|f| !writes.poisons(f));
        output.const_one_scalars.retain(|f| !writes.poisons(f));
        for flags in output.site_nonzero_flags.values_mut() {
            flags.retain(|f| !writes.poisons(f));
        }
        for flags in output.interior_nonzero_flags.values_mut() {
            flags.retain(|f| !writes.poisons(f));
        }
        for flags in output.interior_const_one_flags.values_mut() {
            flags.retain(|f| !writes.poisons(f));
        }
    }

    if let Some((flag, is_one)) = nonzero_dest {
        output.nonzero_scalars.insert(flag.to_owned());
        if is_one {
            output.const_one_scalars.insert(flag.to_owned());
        } else {
            output.const_one_scalars.remove(flag);
        }
    }

    // Record the flags guaranteed non-zero at each site acquired by this node.
    for site in instruction_produced_sites(&node.instruction) {
        if output
            .resources
            .get(&site)
            .is_some_and(|&status| status & LIVE != 0)
        {
            if !before.nonzero.is_empty() {
                output
                    .site_nonzero_flags
                    .insert(site, before.nonzero.clone());
            } else {
                output.site_nonzero_flags.remove(&site);
            }
        }
    }

    // Record the flags guaranteed non-zero / equal to 1 for any frame-interior
    // entry that just transitioned into `InteriorState::Live`.
    for (key, state) in &output.interior_limited {
        if matches!(state, InteriorState::Live { .. }) && !before.live_interiors.contains(key) {
            if !before.nonzero.is_empty() {
                output
                    .interior_nonzero_flags
                    .insert(key.clone(), before.nonzero.clone());
            } else {
                output.interior_nonzero_flags.remove(key);
            }
            if !before.const_one.is_empty() {
                output
                    .interior_const_one_flags
                    .insert(key.clone(), before.const_one.clone());
            } else {
                output.interior_const_one_flags.remove(key);
            }
        }
    }

    // Card SCALAR-FLAG-ACQUIRE-BEFORE-FLAG-WRITE: a non-zero constant write
    // `flag = k` (k != 0) establishes `flag != 0` unconditionally on every
    // concrete path leaving this node, so for every site and live
    // frame-interior entry already live after the transfer, `live ⇒ flag != 0`
    // (and `live ⇒ flag == 1` when `is_one`). Joins intersect across live
    // paths, and any subsequent zero/unknown/poisoning write clears `flag`.
    if let Some((flag, is_one)) = nonzero_dest {
        for (&site, &status) in &output.resources {
            if status & LIVE != 0 {
                output
                    .site_nonzero_flags
                    .entry(site)
                    .or_default()
                    .insert(flag.to_owned());
            }
        }
        for (key, state) in &output.interior_limited {
            if matches!(state, InteriorState::Live { .. }) {
                output
                    .interior_nonzero_flags
                    .entry(key.clone())
                    .or_default()
                    .insert(flag.to_owned());
                if is_one {
                    output
                        .interior_const_one_flags
                        .entry(key.clone())
                        .or_default()
                        .insert(flag.to_owned());
                }
            }
        }
    }

    output.site_nonzero_flags.retain(|site, flags| {
        !flags.is_empty()
            && output
                .resources
                .get(site)
                .is_some_and(|&status| status & LIVE != 0)
    });
    output.interior_nonzero_flags.retain(|key, flags| {
        !flags.is_empty()
            && matches!(
                output.interior_limited.get(key),
                Some(InteriorState::Live { .. })
            )
    });
    output.interior_const_one_flags.retain(|key, flags| {
        !flags.is_empty()
            && matches!(
                output.interior_limited.get(key),
                Some(InteriorState::Live { .. })
            )
    });
}

/// On a branch edge that establishes `source == 0` (or `source != 1`), drop
/// any plain live site / transition any live frame-interior entry whose
/// correlated flag set contradicts that edge.
pub(super) fn refine_nonzero_flag_edge(
    node_id: LegacyNodeId,
    instruction: &LegacyInstruction,
    edge: usize,
    scalar_eq_one_branches: &BTreeMap<LegacyNodeId, (String, bool)>,
    state: &mut AbstractState,
) {
    if state.site_nonzero_flags.is_empty()
        && state.interior_nonzero_flags.is_empty()
        && state.interior_const_one_flags.is_empty()
    {
        return;
    }
    let zero_tested: Option<&str> = match instruction {
        LegacyInstruction::BranchOnNull {
            source,
            true_is_null,
        } => {
            let assume_zero = if edge == 0 {
                *true_is_null
            } else {
                !*true_is_null
            };
            assume_zero.then_some(source.as_str())
        }
        LegacyInstruction::BranchOnResult {
            source,
            comparison,
            literal,
        } if *literal == 0 => {
            let assume_zero = match comparison {
                super::ResultComparison::Eq => edge == 0,
                super::ResultComparison::Ne => edge == 1,
                _ => false,
            };
            assume_zero.then_some(source.as_str())
        }
        _ => None,
    };
    let not_one_tested: Option<&str> = match instruction {
        LegacyInstruction::BranchOnResult {
            source,
            comparison,
            literal,
        } if *literal == 1 => {
            let assume_not_one = match comparison {
                super::ResultComparison::Eq => edge == 1,
                super::ResultComparison::Ne => edge == 0,
                _ => false,
            };
            assume_not_one.then_some(source.as_str())
        }
        LegacyInstruction::NoOp => {
            scalar_eq_one_branches
                .get(&node_id)
                .and_then(|(source, true_is_eq_one)| {
                    let assume_not_one = if *true_is_eq_one {
                        edge == 1
                    } else {
                        edge == 0
                    };
                    assume_not_one.then_some(source.as_str())
                })
        }
        _ => None,
    };
    if let Some(flag) = zero_tested {
        let sites_to_drop: Vec<usize> = state
            .site_nonzero_flags
            .iter()
            .filter_map(|(&site, flags)| flags.contains(flag).then_some(site))
            .collect();
        for site in sites_to_drop {
            if super::correlated_guard_route::plain(state, site) {
                super::correlated_guard_route::drop_site(state, site);
                state.site_nonzero_flags.remove(&site);
            }
        }
        let interiors_to_drop: Vec<(String, String)> = state
            .interior_nonzero_flags
            .iter()
            .filter(|&(_, flags)| flags.contains(flag))
            .map(|(key, _)| key.clone())
            .collect();
        for key in interiors_to_drop {
            state
                .interior_limited
                .insert(key.clone(), InteriorState::Inactive);
            state.interior_nonzero_flags.remove(&key);
            state.interior_const_one_flags.remove(&key);
        }
    }
    if let Some(flag) = not_one_tested {
        let interiors_to_drop: Vec<(String, String)> = state
            .interior_const_one_flags
            .iter()
            .filter(|&(_, flags)| flags.contains(flag))
            .map(|(key, _)| key.clone())
            .collect();
        for key in interiors_to_drop {
            state
                .interior_limited
                .insert(key.clone(), InteriorState::Inactive);
            state.interior_nonzero_flags.remove(&key);
            state.interior_const_one_flags.remove(&key);
        }
    }
}

/// Resolved identity and liveness of an event loop argument for Card V1
/// (§C04.29, `QCore.EventLoopConcurrency`).
enum ResolvedEventLoop {
    Live(String),
    Destroyed,
    Unknown,
}

fn resolve_event_loop(arg: Option<&str>, state: &AbstractState) -> ResolvedEventLoop {
    let Some(name) = arg else {
        return ResolvedEventLoop::Unknown;
    };
    if name == "0" || state.guarded_null.contains(name) {
        return ResolvedEventLoop::Unknown;
    }
    if let Some(ptr) = state.pointers.get(name) {
        if !ptr.derivation.is_identity() || ptr.unknown || ptr.targets.is_empty() {
            return ResolvedEventLoop::Unknown;
        }
        if ptr.targets.len() == 1 {
            let site = *ptr.targets.first().expect("single target");
            let status = state.resources.get(&site).copied().unwrap_or(0);
            if status & LIVE == 0 && status & RELEASED != 0 {
                return ResolvedEventLoop::Destroyed;
            }
            if status & LIVE != 0 && status & RELEASED == 0 && !ptr.may_be_null {
                return ResolvedEventLoop::Live(format!("site:{site}"));
            }
            return ResolvedEventLoop::Unknown;
        }
        let all_released = ptr.targets.iter().all(|site| {
            let status = state.resources.get(site).copied().unwrap_or(0);
            status & LIVE == 0 && status & RELEASED != 0
        });
        if all_released {
            ResolvedEventLoop::Destroyed
        } else {
            ResolvedEventLoop::Unknown
        }
    } else {
        ResolvedEventLoop::Live(format!("name:{name}"))
    }
}

fn loop_state_for_key(
    loop_key: &str,
    state: &AbstractState,
) -> qcore_contract::event_loop_concurrency::LoopState {
    use qcore_contract::event_loop_concurrency::LoopState;

    if let Some(site_str) = loop_key.strip_prefix("site:")
        && let Ok(loop_site) = site_str.parse::<usize>()
    {
        let status = state.resources.get(&loop_site).copied().unwrap_or(0);
        if status & LIVE != 0 && status & RELEASED == 0 {
            return LoopState::Live;
        }
        if status & LIVE == 0 && status & RELEASED != 0 {
            return LoopState::Destroyed;
        }
        return LoopState::Unknown;
    }
    LoopState::Live
}

/// Card V1 (§C04.29, `QCore.EventLoopConcurrency`): apply
/// `resource_event_registered(evl, owner)` and
/// `resource_event_unregistered(evl, owner)` transitions via
/// `decide_register_transition` and per-loop `BoundedLoopSeats`.
#[allow(clippy::too_many_arguments)]
fn apply_event_registrations(
    function: &str,
    line: usize,
    called: &str,
    arguments: &[Option<String>],
    effects: &[qcore_schemas::contract::EventRegistrationEffect],
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    use qcore_contract::event_loop_concurrency::{
        EventOp, RegState, SeatStatus, TransitionDecision, ViolationKind,
        decide_register_transition,
    };
    use qcore_schemas::contract::EventRegistrationOp;

    for effect in effects {
        let loop_arg = arguments.get(effect.loop_param).and_then(Option::as_deref);
        let owner_arg = arguments.get(effect.owner_param).and_then(Option::as_deref);

        let owner_site = match owner_arg.and_then(|name| state.pointers.get(name)) {
            Some(ptr) if ptr.derivation.is_identity() && !ptr.unknown && ptr.targets.len() == 1 => {
                Some(*ptr.targets.first().expect("single target"))
            }
            Some(ptr) => {
                for &site in &ptr.targets {
                    state
                        .event_registrations
                        .insert(site, OwnerEventReg::Unknown);
                }
                None
            }
            None => None,
        };

        let Some(site) = owner_site else {
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: format!(
                        "event-loop-registration-unknown: owner argument to `{called}` could not be resolved to a unique tracked site"
                    ),
                },
            });
            continue;
        };

        let resolved_loop = resolve_event_loop(loop_arg, state);
        let current = state
            .event_registrations
            .get(&site)
            .cloned()
            .unwrap_or(OwnerEventReg::Unregistered);
        let reg_state = match (&current, &resolved_loop) {
            (OwnerEventReg::Unregistered, ResolvedEventLoop::Live(_)) => RegState::Unregistered,
            (OwnerEventReg::Registered(reg_loop), ResolvedEventLoop::Live(target_loop)) => {
                if reg_loop == target_loop {
                    RegState::RegisteredSameLoop
                } else {
                    RegState::RegisteredOtherLoop
                }
            }
            (OwnerEventReg::Registered(_), ResolvedEventLoop::Destroyed) => RegState::LoopDangling,
            (OwnerEventReg::Unregistered, ResolvedEventLoop::Destroyed) => RegState::Unregistered,
            (_, ResolvedEventLoop::Unknown) | (OwnerEventReg::Unknown, _) => RegState::Unknown,
        };
        let op = match effect.op {
            EventRegistrationOp::Register => EventOp::Add,
            EventRegistrationOp::Unregister => EventOp::Del,
        };
        let seat_status = match &resolved_loop {
            ResolvedEventLoop::Live(loop_key) => state
                .event_loop_seats
                .get(loop_key)
                .copied()
                .unwrap_or_default()
                .status(),
            ResolvedEventLoop::Destroyed | ResolvedEventLoop::Unknown => SeatStatus::Unknown,
        };

        match decide_register_transition(reg_state, op, seat_status) {
            TransitionDecision::Ok(RegState::RegisteredSameLoop) => {
                if let ResolvedEventLoop::Live(loop_key) = resolved_loop {
                    let seats = state.event_loop_seats.entry(loop_key.clone()).or_default();
                    if seats.try_add() {
                        state
                            .event_registrations
                            .insert(site, OwnerEventReg::Registered(loop_key));
                    } else {
                        state
                            .event_registrations
                            .insert(site, OwnerEventReg::Unknown);
                        diagnostics.insert(LegacyDiagnostic {
                            function: function.to_owned(),
                            line,
                            kind: LegacyDiagnosticKind::Unsupported {
                                description: format!(
                                    "event-loop-capacity-full: event loop seat budget exhausted at `{called}`"
                                ),
                            },
                        });
                    }
                } else {
                    state
                        .event_registrations
                        .insert(site, OwnerEventReg::Unknown);
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line,
                        kind: LegacyDiagnosticKind::Unsupported {
                            description: format!(
                                "event-loop-registration-unknown: event loop identity unknown at `{called}`"
                            ),
                        },
                    });
                }
            }
            TransitionDecision::Ok(RegState::Unregistered) => {
                if let OwnerEventReg::Registered(prev_loop) = current
                    && let Some(seats) = state.event_loop_seats.get_mut(&prev_loop)
                {
                    seats.release_seat();
                }
                state.event_registrations.remove(&site);
            }
            TransitionDecision::CapacityFull(_) => {
                state
                    .event_registrations
                    .insert(site, OwnerEventReg::Unknown);
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "event-loop-capacity-full: event loop seat budget exhausted at `{called}`"
                        ),
                    },
                });
            }
            TransitionDecision::UnsafeViolation(_, ViolationKind::DanglingLoopHandle) => {
                state
                    .event_registrations
                    .insert(site, OwnerEventReg::Unknown);
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UseAfterRelease {
                        acquisition_line: acquisition_line(acquisition_lines, site),
                    },
                });
            }
            TransitionDecision::RefuseUnknown(_)
            | TransitionDecision::Ok(_)
            | TransitionDecision::UnsafeViolation(_, _) => {
                state
                    .event_registrations
                    .insert(site, OwnerEventReg::Unknown);
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "event-loop-registration-unknown: event-loop registration transition refused at `{called}`"
                        ),
                    },
                });
            }
        }
    }
}

/// Card V1 (§C04.29, `QCore.EventLoopConcurrency`): consult `decide_free`
/// before releasing an owner handle.
fn check_event_registration_on_release(
    function: &str,
    line: usize,
    source: &str,
    state: &mut AbstractState,
    acquisition_lines: &BTreeMap<usize, usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    use qcore_contract::event_loop_concurrency::{FreeDecision, LoopState, RegState, decide_free};

    if state.event_registrations.is_empty() {
        return;
    }
    let Some(pointer) = state.pointers.get(source).cloned() else {
        return;
    };
    for &site in &pointer.targets {
        let Some(owner_reg) = state.event_registrations.remove(&site) else {
            continue;
        };
        let (reg_state, loop_state) = match &owner_reg {
            OwnerEventReg::Unregistered => (RegState::Unregistered, LoopState::Live),
            OwnerEventReg::Registered(loop_key) => (
                RegState::RegisteredSameLoop,
                loop_state_for_key(loop_key, state),
            ),
            OwnerEventReg::Unknown => (RegState::Unknown, LoopState::Unknown),
        };
        match decide_free(reg_state, loop_state) {
            FreeDecision::Safe => {}
            FreeDecision::UnsafeUseAfterRelease => {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::UseAfterRelease {
                        acquisition_line: acquisition_line(acquisition_lines, site),
                    },
                });
            }
            FreeDecision::RefuseUnknown => {
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: format!(
                            "event-loop-registration-unknown: event-loop registration state of `{source}` is unknown at release"
                        ),
                    },
                });
            }
        }
    }
}

// Card FQ-77 (`SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED`): `refine_pointer_null`'s
// decision table, bound to `QCore.ScalarRouteBranchPruning` by single-source
// vectors. Test-only; no decision changes.
#[cfg(test)]
#[path = "../tests/unit/scalar_route_branch_pruning.rs"]
mod branch_pruning_tests;
