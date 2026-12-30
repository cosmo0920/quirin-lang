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

//! Card **CUSTODY-BREAKAGE-SETTER-HANDOFF** (rules 70, 38k): reading a
//! same-unit rule-70 setter call `set(ctx, p)` handed the caller's own
//! allocation as rule 38k's hand-off store `ctx->m = p`.
//!
//! Since CB-4 (`QCore.RetentionPathExitLeak`), a call `set(ctx, p)` to a
//! same-unit setter whose derived summary is rule 70's path retention, handed
//! a tracked identity `p` at a path holder below the caller's unrebound
//! formal, was refused at the exit (`retention-undecided`) with the leak
//! withheld (`Unknown`). The direct store `ctx->m = p` is rule 38k's hand-off
//! (`Safe` under the stated premise `mes_caller_slot`) when H1–H3 and every
//! other rule-38k condition hold.
//!
//! This module states the pure decision: a setter call is admitted as rule
//! 38k's hand-off iff:
//!
//! 1. the callee's summary is a same-unit derived rule-70 path-retention
//!    summary (never a declared contract, never held);
//! 2. every formal of the callee is `Borrowed` with a `None` result;
//! 3. the setter's body consists solely of its unconditional retained stores
//!    (no extra side effects, branches, loops, or unused/aliased parameters);
//! 4. every rule-38k hand-off condition (`member_handoff::decide`, including
//!    H1–H3 and `mes_caller_slot`) holds for the effective store.
//!
//! Any failing condition keeps the call fail-closed (the existing rule-12t
//! retaining call, `Unknown` or `Unsafe`, never `Safe`).
//!
//! The Lean model is `QCore.SetterHandoff`; [`DECISION_VECTORS`] are shared
//! with it.

use crate::member_handoff::{self, Facts as HandoffFacts, Reason as HandoffReason, ValueKind};

/// Why a candidate setter call is not read as rule 38k's hand-off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The callee is not a same-unit derived rule-70 summary (or is held).
    NotDerivedRule70,
    /// Not every formal of the setter is `Borrowed` with a `None` result.
    NonBorrowedFormal,
    /// The setter's body has extra side effects, branches, loops, or
    /// non-retained stores.
    ExtraBodyEffects,
    /// One of rule 38k's hand-off conditions failed.
    Handoff(HandoffReason),
}

impl Reason {
    /// The code the Lean vectors spell (`QCore.SetterHandoff.Reason.code`).
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::NotDerivedRule70 => "notDerivedRule70",
            Self::NonBorrowedFormal => "nonBorrowedFormal",
            Self::ExtraBodyEffects => "extraBodyEffects",
            Self::Handoff(reason) => reason.code(),
        }
    }
}

/// The facts the setter-handoff decision reads (`QCore.SetterHandoff.Facts`,
/// field for field).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub derived_rule70: bool,
    pub all_borrowed: bool,
    pub body_only_retained_stores: bool,
    pub handoff: HandoffFacts,
}

/// The decision (`QCore.SetterHandoff.decide`): `Ok(())` admits the setter
/// call as rule 38k's hand-off; `Err(reason)` keeps it fail-closed.
///
/// # Errors
///
/// The [`Reason`] that refuses.
pub fn decide(f: &Facts) -> Result<(), Reason> {
    if !f.derived_rule70 {
        return Err(Reason::NotDerivedRule70);
    }
    if !f.all_borrowed {
        return Err(Reason::NonBorrowedFormal);
    }
    if !f.body_only_retained_stores {
        return Err(Reason::ExtraBodyEffects);
    }
    member_handoff::decide(&f.handoff).map_err(Reason::Handoff)
}

/// Every fact admitting, for `value`.
#[must_use]
pub fn admitting(value: ValueKind) -> Facts {
    Facts {
        derived_rule70: true,
        all_borrowed: true,
        body_only_retained_stores: true,
        handoff: member_handoff::admitting(value),
    }
}

/// The decision vectors shared with `proof/QCore/SetterHandoff.lean`
/// (`decisionVectors`): `(label, differs_from_admitting, expected_code)`.
pub const DECISION_VECTORS: &[(&str, &str, &str)] = &[
    ("set_ctx(ctx, p)", "value=local", "admit"),
    ("set_ctx(ctx, k_alloc(8))", "", "admit"),
    (
        "declared_set(ctx, p) (not derived rule 70)",
        "derived_rule70",
        "notDerivedRule70",
    ),
    (
        "set_consuming(ctx, p) (non-borrowed formal)",
        "all_borrowed",
        "nonBorrowedFormal",
    ),
    (
        "set_side_effect(ctx, p) (extra body effects)",
        "body_only_retained_stores",
        "extraBodyEffects",
    ),
    (
        "set_ctx(ctx, formal_v) (non-owned value)",
        "value=other",
        "valueShape",
    ),
    (
        "m = ctx; set_ctx(m, p) (non-formal holder)",
        "formal_root",
        "localAliasOfFormal",
    ),
    (
        "set_ctx(ctx->next, p) (deep holder)",
        "place_shape",
        "placeShape",
    ),
    (
        "ctx = other; set_ctx(ctx, p) (rebound formal)",
        "formal_kept",
        "reboundFormal",
    ),
    ("while (c) set_ctx(ctx, p) (in loop)", "not_in_loop", "loop"),
    (
        "use(ctx->buf); set_ctx(ctx, p) (H1 place used)",
        "place_only_at_store",
        "placeUsed",
    ),
    (
        "k_read(0, p, 0); set_ctx(ctx, p) (H2 local used)",
        "local_kept",
        "localUsed",
    ),
    (
        "set_ctx(ctx, p); use(ctx) (borrowed use after)",
        "nothing_released_after",
        "borrowedUseAfter",
    ),
    (
        "set_ctx(tracked_h, p) (tracked owner)",
        "untracked_owner",
        "owner",
    ),
    (
        "set_ctx(ctx, p) (old value bound)",
        "old_value_unbound",
        "ownedOldValue",
    ),
    (
        "k_free(p); set_ctx(ctx, p) (H3 stale value)",
        "value_live_owed",
        "staleValue",
    ),
];

/// The facts a vector's differing-fact spelling stands for.
#[must_use]
pub fn vector_facts(differs: &str) -> Facts {
    let mut facts = admitting(ValueKind::OwnedResult);
    match differs {
        "derived_rule70" => facts.derived_rule70 = false,
        "all_borrowed" => facts.all_borrowed = false,
        "body_only_retained_stores" => facts.body_only_retained_stores = false,
        other => facts.handoff = member_handoff::vector_facts(other),
    }
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_vectors_bind_the_decision() {
        assert_eq!(DECISION_VECTORS.len(), 16);
        for &(label, differs, expected) in DECISION_VECTORS {
            let facts = vector_facts(differs);
            let actual = match decide(&facts) {
                Ok(()) => "admit",
                Err(reason) => reason.code(),
            };
            assert_eq!(actual, expected, "{label} ({differs})");
        }
    }
}
