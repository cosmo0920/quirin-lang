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

//! Card **R130-INSTANCE-TRAIT** (contract specification §C04.23.4, gateway
//! rule 12t): the registration clauses a custody trait's
//! `resource_registration` capability elaborates into, read total-or-reject
//! like every other clause.
//!
//! ```text
//! ensures normal resource_borrowed(config);
//! ensures normal resource_borrowed(data);
//! ensures normal resource_retained_by(data, config);
//! ensures normal resource_return_interior(config, nullable);
//! ensures normal resource_registered(InstanceRegistry, config, outputs, flb_output_exit);
//! ensures normal resource_registered_slot(config, config);
//! ensures normal resource_registered_slot(config, processor);
//! ensures normal resource_registered_slot(data, data);
//! ```
//!
//! The registration adds no permission of its own: every custody fact it
//! relies on is one of the plain clauses beside it, which the loader reads
//! as before. What this reader checks is that those clauses are exactly the
//! capability's lowering, so the trace (which owner keeps what, through
//! which slot) can never disagree with the custody the consumer applies:
//!
//! * the result is `resource_return_interior(OWNER, nullable)`;
//! * the owner is a depth-one `resource_borrowed` pointer with no kind and is
//!   retained by nothing (its own slots are the instance keeping its owner,
//!   which cannot outlive it);
//! * every other slot's parameter is a depth-one `resource_borrowed` pointer
//!   retained, unguarded, by the owner, and every retention the declaration
//!   states is one of those;
//! * the declaration states no other retaining clause.

use std::collections::BTreeMap;

use qcore_schemas::contract::{
    DerivedExtent, ResourceFunctionContract, ResourceKind, ResourceParameterMode,
    ResourceReturnMode,
};
use qcore_schemas::retained_by::{
    RegisteredSlot, Registration, RetainingContract, RetentionHolder,
};

/// `resource_registered(TRAIT, OWNER, LIST, TEARDOWN)`.
pub(super) const REGISTERED: &str = "resource_registered";

/// `resource_registered_slot(P, FIELD)`.
pub(super) const REGISTERED_SLOT: &str = "resource_registered_slot";

/// The depth-one pointer types an owner or a kept parameter may have.
const DEPTH_ONE: [&str; 2] = ["ptr<mut, u8>", "ptr<const, u8>"];

/// Whether `word` is a plain identifier (a trait, member or function name).
fn identifier(word: &str) -> bool {
    let mut chars = word.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// Validate the registration clauses of one declaration whose retaining
/// clauses are already read into `declared`. `None` when the declaration
/// states none.
#[allow(clippy::too_many_arguments)]
pub(super) fn declaration(
    registrations: &[[String; 4]],
    slots: &[(String, String)],
    declared: &RetainingContract,
    contract: &ResourceFunctionContract,
    return_type: &str,
    parameter_types: &[String],
    parameter_kinds: &[Option<ResourceKind>],
    names: &BTreeMap<&str, usize>,
) -> Result<Option<Registration>, String> {
    let [trait_name, owner, list, teardown] = match registrations {
        [] if slots.is_empty() => return Ok(None),
        [] => {
            return Err(format!(
                "`{REGISTERED_SLOT}` stands only beside `{REGISTERED}`"
            ));
        }
        [one] => one,
        _ => return Err(format!("`{REGISTERED}` is stated at most once")),
    };
    for (word, role) in [
        (trait_name, "trait"),
        (list, "list member"),
        (teardown, "teardown function"),
    ] {
        if !identifier(word) || names.contains_key(word.as_str()) {
            return Err(format!(
                "`{REGISTERED}` names a {role} by a plain identifier that is no parameter, \
                 not `{word}`"
            ));
        }
    }
    let index = |name: &str| {
        names
            .get(name)
            .copied()
            .ok_or_else(|| format!("unknown parameter {name}"))
    };
    let pointer = |at: usize, role: &str, name: &str| -> Result<(), String> {
        if !DEPTH_ONE.contains(&parameter_types[at].as_str()) {
            return Err(format!(
                "a registration {role} is a depth-one pointer parameter, not `{name}`"
            ));
        }
        if contract.parameters[at] != ResourceParameterMode::Borrowed {
            return Err(format!(
                "a registration {role} is `resource_borrowed`: the caller keeps custody of \
                 `{name}`"
            ));
        }
        if parameter_kinds[at].is_some() {
            return Err(format!("a registration {role} carries no kind (`{name}`)"));
        }
        Ok(())
    };
    let owner_at = index(owner)?;
    pointer(owner_at, "owner", owner)?;
    if return_type != "ptr<mut, u8>"
        || contract.result
            != (ResourceReturnMode::Derived {
                parameter: owner_at,
                extent: DerivedExtent::Interior,
                nullable: true,
                const_dropped: false,
            })
    {
        return Err(format!(
            "a registration returns the created instance as \
             `resource_return_interior({owner}, nullable)` with result `ptr<mut, u8>`"
        ));
    }
    // Only retentions by the owner stand beside a registration; every other
    // retaining clause rejects, so no clause can make the trace disagree with
    // the custody the consumer applies.
    if !declared.resets.is_empty()
        || !declared.slot_moves.is_empty()
        || !declared.derived_outs.is_empty()
        || !declared.references.is_empty()
        || !declared.callbacks.is_empty()
        || declared.discriminant.is_some()
        || !declared.arms.is_empty()
        || !declared.constructed.is_empty()
        || declared.handoff.is_some()
        || !declared.member_paths.is_empty()
        || !declared.path_retentions.is_empty()
        || !declared.removals.is_empty()
        || !declared.descriptor_cells.is_empty()
    {
        return Err(
            "a registration stands only beside plain parameter predicates and the retentions \
             its slots state"
                .into(),
        );
    }
    let mut registered: Vec<RegisteredSlot> = Vec::with_capacity(slots.len());
    for (parameter, field) in slots {
        let at = index(parameter)?;
        if !identifier(field) {
            return Err(format!(
                "`{REGISTERED_SLOT}` names a member by a plain identifier, not `{field}`"
            ));
        }
        if registered
            .iter()
            .any(|slot| slot.parameter == at && slot.field == *field)
        {
            return Err(format!(
                "duplicate registration slot ({parameter}, {field})"
            ));
        }
        if at != owner_at {
            pointer(at, "kept parameter", parameter)?;
            let retained_by_owner = declared.retentions.iter().any(|retention| {
                retention.retained == at
                    && retention.holder == RetentionHolder::Parameter { index: owner_at }
                    && retention.guard.is_none()
            });
            if !retained_by_owner {
                return Err(format!(
                    "a registration slot of `{parameter}` needs \
                     `resource_retained_by({parameter}, {owner})`: what the instance keeps is \
                     held for as long as the owner's registration lives"
                ));
            }
        }
        registered.push(RegisteredSlot {
            parameter: at,
            field: field.clone(),
        });
    }
    for retention in &declared.retentions {
        if retention.retained == owner_at {
            return Err(format!(
                "a registration owner is retained by nothing: the instance keeping `{owner}` \
                 is a registration slot"
            ));
        }
        if retention.holder != (RetentionHolder::Parameter { index: owner_at })
            || retention.guard.is_some()
            || !registered
                .iter()
                .any(|slot| slot.parameter == retention.retained)
        {
            return Err(
                "beside a registration, every retention is an unguarded retention by the owner \
                 that a registration slot names"
                    .into(),
            );
        }
    }
    Ok(Some(Registration {
        trait_name: trait_name.clone(),
        owner: owner_at,
        list: list.clone(),
        teardown: teardown.clone(),
        slots: registered,
    }))
}
