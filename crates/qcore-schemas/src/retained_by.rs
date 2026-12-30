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

//! Retained pointers (card **CALLEE-RETENTION-CLASS1**, stage (b); contract
//! spec §C04.14, grammar G05, gateway rule 12t).
//!
//! USER DECISION 2026-10-05 (`W48-CALLEE-DECISION-TABLE` class 1, "split by
//! shape"): a callee that keeps a pointer the caller passed — LZ4's stream
//! states keep pointers into `src`, a raw chunk keeps its input instance —
//! states it with
//!
//! ```text
//! ensures normal resource_retained_by(p, h);      // h a parameter, or `global`
//! ensures normal resource_holder_reset(h);        // h forgets what it held
//! ```
//!
//! The caller **keeps custody** of `p`'s object (its mode is
//! `resource_borrowed`), but the object must outlive the holder `h`, or the
//! holder must be reset or destroyed before the object is released. A
//! consumer that cannot establish that refuses the call: the result is
//! `Unknown` (or `Pending` with a named human-resolvable reason), never
//! `Safe`, and releasing `p` while a live holder retains it is a hazard the
//! consumer refuses, not a defect it reports.
//!
//! A declaration carrying either clause is **never** an entry of
//! [`crate::contract::ResourceContracts::functions`] (the §C06.1 precedent):
//! a consumer that knows nothing of retention sees an uncontracted callee, so
//! a retained pointer is never read as borrowed and forgotten.

use serde::{Deserialize, Serialize};

use crate::contract::ResourceFunctionContract;

/// What retains the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "holder")]
pub enum RetentionHolder {
    /// The object the parameter at this index designates.
    Parameter { index: usize },
    /// Storage of static duration, or a holder no caller object denotes (a
    /// file-scope object, a queue another thread drains): it lives for the
    /// program as far as the caller can tell.
    Global,
    /// Card **REFCOUNT-REFERENCE-RETURNING-DECLARATIONS** (§C04.14.2, gateway
    /// rule 13e) & Card **U1** (Nullable-Result Retention): the object the call
    /// returns. Plain `resource_retained_by(p, result)` (`nullable: false`)
    /// requires `resource_return_owned(nonnull)`; explicit
    /// `resource_retained_by(p, result, nullable)` (`nullable: true`) requires
    /// `resource_return_owned(nullable)`, retaining `p` on the non-null branch
    /// only and canceling retention on the `result == NULL` branch.
    Result {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        nullable: bool,
    },
}

/// `resource_retained_by(p, h)`: the parameter at `retained` is kept by `holder`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Retention {
    pub retained: usize,
    pub holder: RetentionHolder,
    /// Card **W43-ABI-ENUM-AND-CONST-PP** (contract spec §C04.14.1, gateway
    /// rule 12w): `… when X OP K`. `None` (the only form before the card, and
    /// the serialized form it keeps) holds at every call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<RetentionGuard>,
    /// Card **FQ-34** (`OPENSSL-DESCRIPTOR-RETENTION`, §C04.14, rule 12t):
    /// the retained position is an `i32` descriptor the caller keeps
    /// (`resource_borrowed(fd)` with `resource_kind(fd, descriptor)`), not a
    /// pointer. Its actual is read as a descriptor name only: a constant
    /// names an open descriptor or none, never static storage or a null
    /// pointer, so it is undecided. `false` (the only form before the card,
    /// and the serialized form it keeps) is a pointer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub descriptor: bool,
}

/// The comparison of a guard (the QUANT-INDEX-CHECKS operator set, §C09.2,
/// evaluated over the mathematical integers).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardRelation {
    Eq,
    Lt,
    Gt,
    Le,
    Ge,
}

impl GuardRelation {
    /// The relation's spelling.
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Le => "<=",
            Self::Ge => ">=",
        }
    }

    /// The relation read from its spelling.
    #[must_use]
    pub fn from_spelling(spelling: &str) -> Option<Self> {
        Some(match spelling {
            "==" => Self::Eq,
            "<" => Self::Lt,
            ">" => Self::Gt,
            "<=" => Self::Le,
            ">=" => Self::Ge,
            _ => return None,
        })
    }

    /// `value OP constant` over the mathematical integers.
    #[must_use]
    pub const fn holds(self, value: i128, constant: i128) -> bool {
        match self {
            Self::Eq => value == constant,
            Self::Lt => value < constant,
            Self::Gt => value > constant,
            Self::Le => value <= constant,
            Self::Ge => value >= constant,
        }
    }
}

/// `when X OP K`: the clause holds exactly at the calls whose actual at the
/// integer parameter `parameter` is decided to satisfy `X OP K`; an actual
/// decided not to satisfy it drops the clause, and an undecided one keeps it
/// (the cautious reading, the union of every guarded clause).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RetentionGuard {
    pub parameter: usize,
    pub relation: GuardRelation,
    pub constant: i128,
    /// The value range of the parameter's declared integer spelling. A call
    /// site's value outside it is converted by C before the callee sees it,
    /// so it is not decided.
    pub low: i128,
    pub high: i128,
}

/// What a call site's actual decides about a guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardDecision {
    /// The actual is a value in range that satisfies the guard: the clause
    /// is in force.
    Holds,
    /// The actual is a value in range that does not: the clause is not.
    Fails,
    /// Anything else: the cautious reading keeps the clause in force.
    Undecided,
}

impl RetentionGuard {
    /// Whether the guard holds of a value.
    #[must_use]
    pub const fn holds(self, value: i128) -> bool {
        self.relation.holds(value, self.constant)
    }

    /// The decision for a call site whose actual is `value` (`None`: not
    /// decided).
    #[must_use]
    pub const fn decide(self, value: Option<i128>) -> GuardDecision {
        match value {
            Some(value) if self.low <= value && value <= self.high => {
                if self.holds(value) {
                    GuardDecision::Holds
                } else {
                    GuardDecision::Fails
                }
            }
            _ => GuardDecision::Undecided,
        }
    }

    /// Whether the clause stays in force under the decision: everywhere but
    /// a decided failure.
    #[must_use]
    pub const fn in_force(decision: GuardDecision) -> bool {
        !matches!(decision, GuardDecision::Fails)
    }
}

/// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (contract spec §C04.14,
/// gateway rule 12t; USER DECISION 2026-10-16, "Tracked holder path"):
/// `resource_retained_by(p, F.FIELD[.FIELD])`, a holder reached through a
/// member of the formal `root`, spelled as a path and tracked at the call.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PathRetention {
    pub retained: usize,
    /// The formal the holder path starts at.
    pub root: usize,
    /// The member names after the formal, outermost first (never empty).
    pub fields: Vec<String>,
}

/// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (contract spec §C04.14,
/// rule 12t; USER DECISION 2026-10-16, "R3: quant state"): `quant live
/// #H: #holds(P) |-> #absent;`. After the call the holder `H` no longer holds
/// the registration of `P`; every other registration it holds is unchanged.
/// Card **CG10-MEMBER-STORE-RETAINED-BY** (gateway rule 70): a member path
/// below the formal `root` that the callee's body overwrote, derived from the
/// body and never written by the loader. A call decides it only where the
/// actual at `root` followed by `fields` is a path holder of the calling
/// function (rule 12t's premise P-HOLDER-PATH-STABLE); otherwise the call
/// refuses, whatever value the body stored there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct OverwrittenPath {
    /// The formal the path starts at.
    pub root: usize,
    /// The member names after the formal, outermost first (never empty).
    pub fields: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Removal {
    pub retained: usize,
    pub holder: usize,
}

/// A declaration with retention clauses: its custody contract (every retained
/// pointer and every reset holder `resource_borrowed`), its retentions and
/// the parameters whose holders it resets. Card SLOT-MOVE-AND-INTERIOR-BORROW:
/// also a declaration with slot-move or derived-out-slot clauses, withheld
/// from the function map the same way.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RetainingContract {
    pub contract: ResourceFunctionContract,
    /// In clause order; at most one per retained parameter.
    pub retentions: Vec<Retention>,
    /// `resource_holder_reset(h)`, in clause order; at most one per parameter.
    pub resets: Vec<usize>,
    /// Card **SLOT-MOVE-AND-INTERIOR-BORROW** (§C04.15, rule 12x):
    /// `resource_slot_moved(s, n)`, in clause order; at most one per slot.
    /// Omitted when empty, so every retaining declaration before the card
    /// serializes as it did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slot_moves: Vec<crate::slot_move::SlotMove>,
    /// Card **SLOT-MOVE-AND-INTERIOR-BORROW** (§C04.16, rule 12z):
    /// `resource_out_derived(s, p, n)`, in clause order; at most one per slot.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derived_outs: Vec<crate::slot_move::DerivedOut>,
    /// Card **REFCOUNT-RESOURCE-KIND** (§C04.17, rule 13b):
    /// `resource_reference_kept(p)` / `resource_reference_dropped(p)`, in
    /// clause order; at most one per declaration. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<crate::reference_count::ReferenceClause>,
    /// Card **REFCOUNT-RESOURCE-KIND** (rule 13c): set only in a translation
    /// unit whose own body of the declaration does not validate its reference
    /// clause. Every call there refuses (`reference-withdrawn`); the
    /// declaration is not dropped from the table, so no inference reads the
    /// body in its place (the neutral reading is never admitted). Never set
    /// by the loader; omitted when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub references_withdrawn: bool,
    /// Card **CG22-CALLBACK-REGISTRY-CONTRACT** (§C04.19, rules 13u–13x):
    /// the callback clauses, in clause order. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub callbacks: Vec<crate::callback::CallbackClause>,
    /// Card **CG22-CALLBACK-REGISTRY-CONTRACT** (rule 13y): set only in a
    /// translation unit whose own body of the declaration does not validate
    /// a checked callback clause. Every call there refuses
    /// (`callback-withdrawn`); the declaration is not dropped, so no
    /// inference reads the body in its place. Never set by the loader;
    /// omitted when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub callbacks_withdrawn: bool,
    /// Card **CG22-OP-CALLBACKS-AND-SERVED-QUEUES** (§C04.19.2, rule 12o):
    /// `requires resource_discriminant(P, FIELD, MASK)`. Omitted when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discriminant: Option<crate::arm_release::Discriminant>,
    /// Card **CG22-OP-CALLBACKS-AND-SERVED-QUEUES** (rule 12o): the arm
    /// clauses, in clause order. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arms: Vec<crate::arm_release::ArmClause>,
    /// Card **CG22-OP-CALLBACKS-AND-SERVED-QUEUES** (rule 12o): set only in a
    /// translation unit whose own body of the declaration does not validate
    /// its arms. Every call there refuses (`arm-withdrawn`); never set by the
    /// loader; omitted when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub arms_withdrawn: bool,
    /// Card **OP-CONSTRUCTOR-DECLARATIONS** (§C04.19.4, rules 12o, 13w,
    /// 14e): the result state a constructor states. Omitted when empty.
    #[serde(
        default,
        skip_serializing_if = "crate::constructed_state::ConstructedState::is_empty"
    )]
    pub constructed: crate::constructed_state::ConstructedState,
    /// Card **OP-CONSTRUCTOR-DECLARATIONS** (rule 14e): set only in a
    /// translation unit whose own body of the declaration does not validate
    /// its stated result state. The state is then read nowhere in that unit
    /// (the result is tracked, its member and discriminant undecided); never
    /// set by the loader; omitted when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub constructed_withdrawn: bool,
    /// Card **SUPPLIED-OWNED-RETURN-CODE-HANDOFF** (§C04.19.5, rule 12m): a
    /// formal the callback takes depending on its return code (`quant live
    /// #P: #owner |-> #callback when GUARD;`). Read only by rule 12m's
    /// candidate decision; a direct call of the declaration refuses. Omitted
    /// when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff: Option<crate::handoff::HandOff>,
    /// Card **OP-CALLBACK-MEMBER-PATH-RELEASE** (§C04.19.6, rule 30): the
    /// state the call leaves at member paths of a formal's object (`quant
    /// live #P: TAG.PATH |-> STATE [when GUARD];`), in clause order, one per
    /// path. Read only by rule 30's composition at a callback invocation; a
    /// direct call of the declaration refuses. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub member_paths: Vec<crate::member_path::MemberPathState>,
    /// Card **OP-CALLBACK-MEMBER-PATH-RELEASE** (rule 30): set only in a
    /// translation unit whose own body of the declaration contradicts a
    /// stated member path. The candidate then has no contract in force
    /// there; never set by the loader; omitted when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub member_paths_withdrawn: bool,
    /// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (rule 12t): the
    /// retentions whose holder is a path below a formal, in clause order.
    /// Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path_retentions: Vec<PathRetention>,
    /// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (rule 12t): the
    /// removals of one registration, in clause order. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removals: Vec<Removal>,
    /// Card **CG10-MEMBER-STORE-RETAINED-BY** (rule 70): the member paths
    /// below a formal the body overwrote, set only by the gateway's derived
    /// retention summary, never by the loader. Omitted when empty, so every
    /// declaration before the card serializes as it did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overwritten_paths: Vec<OverwrittenPath>,
    /// Card **MK-EVENT-DESCRIPTOR-QUANT** (§C04.6.2, rule 38): the
    /// declaration's descriptor cells, canonical. Omitted when empty, so every
    /// retaining declaration before the card serializes as it did.
    #[serde(
        default,
        skip_serializing_if = "crate::descriptor_cell::DescriptorCells::is_empty"
    )]
    pub descriptor_cells: crate::descriptor_cell::DescriptorCells,
    /// S3 scoped prerequisites and record-type lifetime protocols. Consumers
    /// without a scoped discharge must refuse, never use only custody modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifetime: Option<crate::loop_lifetime::LoopLifetimeContract>,
    /// Card **R130-INSTANCE-TRAIT** (contract specification §C04.23, gateway
    /// rule 12t): the registration a custody trait's `resource_registration`
    /// capability states, elaborated from `quant #via TRAIT;`. Omitted when
    /// absent, so every retaining declaration before the card serializes as
    /// it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration: Option<Registration>,
    /// Card **O00-CHUNK-BACKEND-CONSTRUCTORS** (contract specification
    /// §C04.34, gateway rule 126): the parameter member that also holds a
    /// non-null result and is invalid after a null one. Omitted when absent,
    /// so every retaining declaration before the card serializes as it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_result: Option<PublishedResult>,
}

/// Card **O00-CHUNK-BACKEND-CONSTRUCTORS** (§C04.34, rule 126):
/// `resource_result_published(P, TAG.FIELD, CLOSER, ...)`. After a non-null
/// result `P->FIELD` is that result; after a null result it is indeterminate:
/// its old value, or a pointer to an object the callee has already released.
/// `closers` are the functions that release the member's object while they
/// only borrow `P`; no other declaration may do so.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PublishedResult {
    /// The parameter `P`.
    pub parameter: usize,
    /// The record tag `TAG` of the object `P` designates.
    pub tag: String,
    /// The direct member `FIELD` of that record.
    pub field: String,
    /// In clause order, distinct, never empty.
    pub closers: Vec<String>,
}

/// Card **R130-INSTANCE-TRAIT** (§C04.23): `resource_registered(TRAIT,
/// OWNER, LIST, TEARDOWN)` with its `resource_registered_slot(P, FIELD)`
/// clauses. The call creates one or more instances, links each into the list
/// `LIST` of the object at `owner` and returns one of them (the result is an
/// interior of the owner, `resource_return_interior(owner, nullable)`); each
/// slot says which argument every instance keeps and in which member. A slot of the owner
/// itself is an instance (or an object it owns) keeping its own owner, which
/// cannot outlive the owner and discharges; every other slot's parameter is
/// retained by the owner (`resource_retained_by(P, owner)`), so the
/// retention ends only when the owner is released. `teardown` names what
/// ends a registration in the library and is a trace: no consumer ends a
/// registration on it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Registration {
    /// The custody trait the declaration bound.
    pub trait_name: String,
    /// The owner formal (the registration list's container).
    pub owner: usize,
    /// The owner's member list the instance is linked into.
    pub list: String,
    /// The library function that tears a registration down (trace only).
    pub teardown: String,
    /// In clause order; each `(parameter, field)` at most once.
    pub slots: Vec<RegisteredSlot>,
}

/// One `resource_registered_slot(P, FIELD)`: the created instance keeps the
/// parameter `P` in its member `FIELD` (or, for the owner, through the
/// member object `FIELD` the instance owns).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RegisteredSlot {
    pub parameter: usize,
    pub field: String,
}

impl Registration {
    /// The slot through which the instance keeps the parameter at `index`,
    /// if any (the first in clause order).
    #[must_use]
    pub fn slot_of(&self, index: usize) -> Option<&str> {
        self.slots
            .iter()
            .find(|slot| slot.parameter == index)
            .map(|slot| slot.field.as_str())
    }
}

impl RetainingContract {
    /// A condition-bearing declaration is visible only to the S3 consumer.
    #[must_use]
    pub fn is_condition_bearing(&self) -> bool {
        self.lifetime
            .as_ref()
            .is_some_and(|l| !l.bindings.is_empty() || !l.blocks.is_empty())
    }
    /// True when this retaining declaration carries only `member_paths`
    /// (`quant live #p: T.f |-> #released;`) beside its custody contract,
    /// with no other side-table clauses and not withdrawn.
    #[must_use]
    pub fn is_member_paths_only(&self) -> bool {
        if self.member_paths.is_empty() || self.member_paths_withdrawn {
            return false;
        }
        let mut stripped = self.clone();
        stripped.member_paths.clear();
        stripped == Self::custody_only(self.contract.clone())
    }

    /// Card **RK-OP-DESTROY-FORMAL-IDENTITY** (rule 12o): true when this
    /// retaining declaration is a type-switched release whose own body may
    /// seed entry custody from `self.contract`:
    ///
    /// * it declares a `discriminant` and non-empty `arms` with an `otherwise`
    ///   arm (so the discriminant is total under rule 12o);
    /// * the discriminated formal is declared `Released` in `self.contract`;
    /// * `callbacks_withdrawn` is false, and every callback clause (if any) is
    ///   a `MemberInvoked` on that same discriminated formal (as
    ///   `rd_kafka_op_destroy` and `rd_kafka_op_err_destroy` carry
    ///   `rko_op_cb`);
    /// * no other side-table clause is present.
    ///
    /// `arms_withdrawn` is permitted here because a delegating wrapper's own
    /// body (such as `rd_kafka_op_err_destroy` calling `rd_kafka_op_destroy`)
    /// has no `switch` on the discriminant; `arms_withdrawn` continues to
    /// refuse callers of the wrapper in its defining unit fail-closed, while
    /// entry seeding still checks the wrapper's own body against its declared
    /// `Released` formal.
    #[must_use]
    pub fn is_type_switched_release_entry(&self) -> bool {
        let Some(discriminant) = &self.discriminant else {
            return false;
        };
        if self.arms.is_empty() || !crate::arm_release::has_otherwise(&self.arms) {
            return false;
        }
        if !matches!(
            self.contract.parameters.get(discriminant.parameter),
            Some(crate::contract::ResourceParameterMode::Released { .. })
        ) {
            return false;
        }
        if self.callbacks_withdrawn {
            return false;
        }
        if !self.callbacks.iter().all(|clause| {
            matches!(
                clause,
                crate::callback::CallbackClause::MemberInvoked {
                    object: crate::callback::MemberObject::Parameter { index },
                    ..
                } if *index == discriminant.parameter
            )
        }) {
            return false;
        }
        let mut stripped = self.clone();
        stripped.discriminant = None;
        stripped.arms.clear();
        stripped.arms_withdrawn = false;
        stripped.callbacks.clear();
        stripped == Self::custody_only(self.contract.clone())
    }

    /// An initially empty side declaration, withheld from the function map.
    #[must_use]
    pub fn custody_only(contract: ResourceFunctionContract) -> Self {
        Self {
            contract,
            retentions: Vec::new(),
            resets: Vec::new(),
            slot_moves: Vec::new(),
            derived_outs: Vec::new(),
            references: Vec::new(),
            references_withdrawn: false,
            callbacks: Vec::new(),
            callbacks_withdrawn: false,
            discriminant: None,
            arms: Vec::new(),
            arms_withdrawn: false,
            constructed: Default::default(),
            constructed_withdrawn: false,
            handoff: None,
            member_paths: Vec::new(),
            member_paths_withdrawn: false,
            path_retentions: Vec::new(),
            removals: Vec::new(),
            overwritten_paths: Vec::new(),
            descriptor_cells: crate::descriptor_cell::DescriptorCells::default(),
            lifetime: None,
            registration: None,
            published_result: None,
        }
    }
    /// Whether the declaration retains a pointer or resets a holder (rule
    /// 12t's own clauses), as opposed to carrying only slot clauses.
    #[must_use]
    pub fn retains(&self) -> bool {
        self.lifetime.is_some()
            || self.registration.is_some()
            || !self.retentions.is_empty()
            || !self.resets.is_empty()
            || !self.path_retentions.is_empty()
            || !self.removals.is_empty()
            || !self.overwritten_paths.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arm_release::{ArmClause, ArmEffect, ArmGuard, Discriminant};
    use crate::callback::{CallbackActual, CallbackClause, CallbackMember, MemberObject};
    use crate::contract::{ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode};

    fn type_switched_release(nullable: bool) -> RetainingContract {
        let mut contract = RetainingContract::custody_only(ResourceFunctionContract::new(
            [ResourceParameterMode::Released { nullable }],
            ResourceReturnMode::None,
        ));
        contract.discriminant = Some(Discriminant {
            parameter: 0,
            field: "rko_type".to_owned(),
            mask: 0,
        });
        contract.arms = vec![
            ArmClause {
                guard: ArmGuard::Equals { value: 1 },
                effect: ArmEffect::Released {
                    path: "payload".to_owned(),
                },
            },
            ArmClause {
                guard: ArmGuard::Otherwise,
                effect: ArmEffect::Empty,
            },
        ];
        contract
    }

    #[test]
    fn type_switched_release_entry_accepts_valid_shapes() {
        let nonnull = type_switched_release(false);
        assert!(nonnull.is_type_switched_release_entry());

        let mut nullable_with_member_cb = type_switched_release(true);
        nullable_with_member_cb
            .callbacks
            .push(CallbackClause::MemberInvoked {
                object: MemberObject::Parameter { index: 0 },
                member: CallbackMember {
                    tag: "rd_kafka_op_s".to_owned(),
                    path: "rko_op_cb".to_owned(),
                },
                actuals: vec![CallbackActual::Parameter { index: 0 }],
                slot: false,
            });
        assert!(nullable_with_member_cb.is_type_switched_release_entry());

        // `arms_withdrawn` on a delegating wrapper's own body does not block
        // entry seeding (callers in the defining unit still refuse).
        let mut withdrawn_arms = nullable_with_member_cb.clone();
        withdrawn_arms.arms_withdrawn = true;
        assert!(withdrawn_arms.is_type_switched_release_entry());
    }

    #[test]
    fn type_switched_release_entry_refuses_ineligible_shapes() {
        // No discriminant.
        let mut no_disc = type_switched_release(true);
        no_disc.discriminant = None;
        assert!(!no_disc.is_type_switched_release_entry());

        // No `otherwise` arm.
        let mut no_otherwise = type_switched_release(true);
        no_otherwise
            .arms
            .retain(|arm| arm.guard != ArmGuard::Otherwise);
        assert!(!no_otherwise.is_type_switched_release_entry());

        // Borrowed formal.
        let mut borrowed = type_switched_release(true);
        borrowed.contract.parameters[0] = ResourceParameterMode::Borrowed;
        assert!(!borrowed.is_type_switched_release_entry());

        // Withdrawn callbacks.
        let mut cb_withdrawn = type_switched_release(true);
        cb_withdrawn.callbacks_withdrawn = true;
        assert!(!cb_withdrawn.is_type_switched_release_entry());

        // Non-MemberInvoked callback clause.
        let mut invoked = type_switched_release(true);
        invoked.callbacks.push(CallbackClause::Invoked {
            callback: 0,
            actuals: Vec::new(),
            null_default: false,
        });
        assert!(!invoked.is_type_switched_release_entry());

        // MemberInvoked on a different parameter.
        let mut wrong_param_cb = type_switched_release(true);
        wrong_param_cb
            .callbacks
            .push(CallbackClause::MemberInvoked {
                object: MemberObject::Parameter { index: 1 },
                member: CallbackMember {
                    tag: "rd_kafka_op_s".to_owned(),
                    path: "rko_op_cb".to_owned(),
                },
                actuals: Vec::new(),
                slot: false,
            });
        assert!(!wrong_param_cb.is_type_switched_release_entry());

        // Additional side-table clause (retention).
        let mut with_retention = type_switched_release(true);
        with_retention.retentions.push(Retention {
            retained: 0,
            holder: RetentionHolder::Global,
            guard: None,
            descriptor: false,
        });
        assert!(!with_retention.is_type_switched_release_entry());
    }
}
