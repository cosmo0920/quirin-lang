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
//! Card **CB-3** (gateway rule 74aa): a body that stores a pointer it never
//! binds into a member of an aggregate it tracks publishes no derived summary.
//!
//! ## The gap
//!
//! O04-B08's admitted store `BASE->FIELD = NAME` ([`crate::aggregate_store`])
//! links `NAME`'s identity under `BASE` when the body binds `NAME`, and lowers
//! to an identity-free `AggregateStore` when it never does
//! ([`crate::aggregate_store::StoredValue::Untracked`]). A formal the body
//! only stores is never bound, so the W4 derivation reads it `Borrowed`. For
//! Fluent Bit's `object_from_variant` (`plugins/processor_fts/fts_logs.c`):
//!
//! ```c
//! obj = cfl_object_create(); if (!obj) return NULL;
//! obj->type = CFL_OBJECT_KVLIST; obj->variant = v; return obj;
//! ```
//!
//! the summary `Borrowed(v)`, `Owned(nullable)` result was published, so a
//! caller that hands it an owned `v` keeps `v`'s obligation after the call.
//! `copy_object` (`v = fts_copy_value(...); obj = object_from_variant(v);
//! if (!obj) cfl_variant_destroy(v); return obj;`) was reported as a leak of
//! `v` that does not exist (the returned object owns it and
//! `cfl_object_destroy` frees it), and a caller that released `v` after a
//! successful call and then destroyed the object (a double release) was
//! `Safe`. Rule [74a](../../../docs/agents/rules/74a.md) records that a formal
//! stored into the body's own result is never derived and that every caller
//! sees an uncontracted callee; it held on rule 10v's route only.
//!
//! ## The rule
//!
//! [`stores`] records, once per body from the same token stream the importer
//! classifies, every statement `BASE->FIELD = VALUE` that the importer lowers
//! to an `AggregateStore` of a **pointer** member whose value is a single
//! declared pointer the body never binds (exactly the
//! `StoredValue::Untracked` class of a pointer field). [`withholds`] is the
//! W4 gate's question: a body with such a store establishes no summary, so
//! every caller sees an uncontracted callee (`Unknown`), never a `Borrowed`
//! reading of a pointer whose object the body's aggregate now holds. Scalar
//! members, the null constant and bound (linked) values are unchanged.
//!
//! A positive reading of the adoption (the call's result holding the actual
//! at `FIELD`, the actual kept on the result's null edge) is not made here:
//! it needs a derived adoption summary and its call-site field link
//! (follow-up CUSTODY-BREAKAGE-HELPER-ADOPTION).
//!
//! The Lean model is `QCore.UntrackedMemberStore`; [`DECISION_VECTORS`] are
//! shared with it.

use std::collections::BTreeMap;

use crate::aggregate_store::{AggregateStoreBases, StoredValue, admitted_store, classify_value};
use crate::borrowed_actual::UntrackedBases;
use crate::legacy_c::{LegacyCfg, LegacyInstruction};
use crate::typed_field_access::{FunctionTypes, TypedAccessModel};

/// The class of an admitted aggregate store's value, as the summary gate
/// reads it. `QCore.UntrackedMemberStore.StoreClass` is the same type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreClass {
    /// A scalar expression into a scalar member.
    Scalar,
    /// The null pointer constant into a pointer member.
    NullConstant,
    /// A pointer the body binds: the store links its identity (O04-B08).
    BoundPointer,
    /// A pointer the body never binds into a pointer member.
    UntrackedPointer,
}

impl StoreClass {
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::NullConstant => "null-constant",
            Self::BoundPointer => "bound-pointer",
            Self::UntrackedPointer => "untracked-pointer",
        }
    }
}

/// The summary gate's decision for one store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SummaryDecision {
    /// The store leaves the W4 gate unchanged.
    Unchanged,
    /// The body publishes no derived summary.
    Withhold,
}

impl SummaryDecision {
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::Withhold => "withhold",
        }
    }
}

/// `QCore.UntrackedMemberStore.decide` is the same function.
pub(crate) fn decide(class: StoreClass) -> SummaryDecision {
    match class {
        StoreClass::UntrackedPointer => SummaryDecision::Withhold,
        StoreClass::Scalar | StoreClass::NullConstant | StoreClass::BoundPointer => {
            SummaryDecision::Unchanged
        }
    }
}

/// The decision vectors shared with `proof/QCore/UntrackedMemberStore.lean`
/// (`decisionVectors`): `(class, decision)`.
#[cfg(test)]
pub(crate) const DECISION_VECTORS: &[(&str, &str)] = &[
    ("scalar", "unchanged"),
    ("null-constant", "unchanged"),
    ("bound-pointer", "unchanged"),
    ("untracked-pointer", "withhold"),
];

/// The typed facts the importer classifies an aggregate store with.
pub(crate) struct StoreFacts<'a> {
    pub(crate) bases: &'a AggregateStoreBases,
    pub(crate) model: &'a TypedAccessModel,
    pub(crate) types: &'a FunctionTypes,
    pub(crate) untracked: &'a UntrackedBases,
}

/// Tokens after which a statement starts.
fn starts_statement(previous: Option<&&str>) -> bool {
    matches!(
        previous.copied(),
        None | Some(";" | "{" | "}" | ")" | "else" | ":")
    )
}

/// Every admitted pointer-member store of `body` whose value is a pointer the
/// body never binds, keyed by its place, each with the stored name. Only
/// places the finished `cfg` lowered to an `AggregateStore` are kept, so a
/// statement another route lowered is not read here.
pub(crate) fn stores(
    cfg: &LegacyCfg,
    body: &[&str],
    facts: &StoreFacts<'_>,
    is_null_constant: impl Fn(&[&str]) -> bool + Copy,
) -> BTreeMap<String, String> {
    let lowered = cfg
        .nodes
        .iter()
        .filter_map(|node| match &node.instruction {
            LegacyInstruction::AggregateStore { place } => Some(place.as_str()),
            _ => None,
        })
        .collect::<std::collections::BTreeSet<_>>();
    if lowered.is_empty() {
        return BTreeMap::new();
    }
    let mut found = BTreeMap::new();
    for (equal, text) in body.iter().enumerate() {
        // `=` alone: the lexer emits `==`, `<=`, `+=` … byte by byte.
        // A compound operator's first byte stands where `FIELD` must, so the
        // admitted destination below never matches one.
        if *text != "=" || equal < 4 || body.get(equal + 1) == Some(&"=") {
            continue;
        }
        let left = &body[equal - 4..equal];
        if !starts_statement(equal.checked_sub(5).and_then(|at| body.get(at))) {
            continue;
        }
        let Some(store) = admitted_store(left, facts.bases, facts.model, facts.types) else {
            continue;
        };
        if !lowered.contains(store.place.as_str()) {
            continue;
        }
        let end = body[equal + 1..]
            .iter()
            .position(|text| *text == ";")
            .map_or(body.len(), |at| equal + 1 + at);
        let right = &body[equal + 1..end];
        let class = match (
            store.pointer_field,
            classify_value(
                &store,
                right,
                facts.model,
                facts.types,
                facts.untracked,
                is_null_constant,
            ),
        ) {
            (false, Some(StoredValue::Untracked)) => StoreClass::Scalar,
            (true, Some(StoredValue::Null)) => StoreClass::NullConstant,
            (true, Some(StoredValue::Tracked(_))) => StoreClass::BoundPointer,
            (true, Some(StoredValue::Untracked)) => StoreClass::UntrackedPointer,
            _ => continue,
        };
        if decide(class) != SummaryDecision::Withhold {
            continue;
        }
        let name = right
            .iter()
            .copied()
            .find(|text| *text != "(" && *text != ")")
            .unwrap_or_default();
        found.insert(store.place.clone(), name.to_owned());
    }
    found
}

/// The W4 gate's question: whether `cfg` holds a store [`decide`] withholds
/// (only such stores are recorded).
pub(crate) fn withholds(cfg: &LegacyCfg) -> bool {
    !cfg.untracked_member_stores.is_empty()
}

#[cfg(test)]
#[path = "../tests/unit/untracked_member_store.rs"]
mod tests;
