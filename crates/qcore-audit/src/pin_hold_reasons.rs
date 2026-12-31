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

//! The concrete reason of every contract-pin-mismatch hold, on the row it
//! holds (card **W47-PIN-MISMATCH-ROW-REASON**; contract spec §C06.2, gateway
//! rule 10i).
//!
//! A call to a pinned declaration whose lock does not match the audited source
//! refuses its statement with the generic ``call to `NAME` whose pinned
//! contract is not in force: the audited source does not match its lock
//! (contract-pin-mismatch)``, while the declaration's mismatch reason
//! (`no-lock`, `not-in-lock`, `contract-changed`, `source-changed`, etc.) and
//! difference account were published only in the contract sidecar's run-wide
//! `contract_revision` section. A `Pending` row claims that a named human act
//! alone stands between it and `Safe` (§L21.2), so the row itself names each
//! withheld declaration and its concrete mismatch reason: this module adds one
//! member, `pin_holds`, to every published function row that records at least
//! one pin-mismatch held-call refusal.
//!
//! Additive only: the member never changes a status, a diagnostic or a count,
//! and a row with no pin-mismatch held call is byte-identical. The held
//! callees are read only from the exact refusal the gateway mints
//! (`qcore_c_gateway::legacy_c::pin_hold::held_call`), whose prefix
//! (`qcore_pin_mismatch__`) no source can spell. Fail-closed: a pin-held
//! callee the contract environment does not withhold in `pin_mismatch()` is an
//! error, so a row is never published holding a pin-mismatch call whose reason
//! is unknown.

use std::collections::BTreeSet;

use qcore_c_gateway::legacy_c::pin_hold::{CONTRACT_PIN_MISMATCH, held_call};
use qcore_schemas::contract::ResourceContracts;
use serde_json::{Value, json};

/// The function-row member this module adds.
pub const MEMBER: &str = "pin_holds";

/// The pin-mismatch held callees a function row records, in deterministic name
/// order.
#[must_use]
pub fn pin_held_callees(function_row: &Value) -> BTreeSet<String> {
    function_row["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|diagnostic| diagnostic["description"].as_str().and_then(held_call))
        .map(str::to_owned)
        .collect()
}

/// The `pin_holds` value of one function row: `None` when it holds no
/// pin-mismatch call, an error when a pin-held callee has no withheld
/// declaration in `contracts.pin_mismatch()`.
pub fn row_pin_holds(
    function_row: &Value,
    contracts: &ResourceContracts,
) -> Result<Option<Value>, String> {
    let callees = pin_held_callees(function_row);
    if callees.is_empty() {
        return Ok(None);
    }
    let mut entries = Vec::with_capacity(callees.len());
    for callee in &callees {
        let withheld = contracts.pin_mismatch().get(callee).ok_or_else(|| {
            format!(
                "function `{}` holds a call to `{callee}` for a contract pin mismatch, but the \
                 contract environment withholds no declaration of that name: its mismatch reason \
                 is unknown",
                function_row["function"].as_str().unwrap_or_default()
            )
        })?;
        entries.push(json!({
            "declaration": callee,
            "module": withheld.module,
            "reason": withheld.reason.as_str(),
            "lock": withheld.lock,
            "detail": withheld.detail,
            "reason_code": CONTRACT_PIN_MISMATCH,
        }));
    }
    Ok(Some(Value::Array(entries)))
}

/// Add `pin_holds` to every function row of one unit row that holds a
/// pin-mismatch call. Nothing else in the row changes.
pub fn annotate_unit(unit_row: &mut Value, contracts: &ResourceContracts) -> Result<(), String> {
    let Some(functions) = unit_row["functions"].as_array_mut() else {
        return Ok(());
    };
    for function in functions {
        if let Some(holds) = row_pin_holds(function, contracts)? {
            function[MEMBER] = holds;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use qcore_c_gateway::legacy_c::pin_hold::{
        dependency_hold_description, hold_description, library_version_hold_description,
    };
    use qcore_contract::contract_loader::load_resource_contract_sources;
    use qcore_schemas::contract_revision::PinMismatchReason;
    use serde_json::json;

    use super::{annotate_unit, row_pin_holds};

    const CONTRACTS: &str = "module contract;

extern fn a_open(h: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_return_none();
};

extern fn b_read(h: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_return_none();
};

extern fn c_write(h: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_return_none();
};

extern fn d_close(h: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(h, nonnull);
    ensures normal resource_return_none();
};
";

    fn contracts_with_all_four_reasons() -> qcore_schemas::contract::ResourceContracts {
        let mut contracts = load_resource_contract_sources(&BTreeMap::from([(
            "k.qcore".to_owned(),
            CONTRACTS.to_owned(),
        )]))
        .unwrap();
        contracts
            .withhold_for_pin_mismatch(
                "a_open",
                "k.qcore".to_owned(),
                PinMismatchReason::NoLock,
                None,
                "no contracts.lock covers `k.qcore`".to_owned(),
            )
            .unwrap();
        contracts
            .withhold_for_pin_mismatch(
                "b_read",
                "k.qcore".to_owned(),
                PinMismatchReason::NotInLock,
                Some("contracts.lock".to_owned()),
                "the lock has no pinned entry for `b_read`".to_owned(),
            )
            .unwrap();
        contracts
            .withhold_for_pin_mismatch(
                "c_write",
                "k.qcore".to_owned(),
                PinMismatchReason::ContractChanged,
                Some("contracts.lock".to_owned()),
                "the contract text changed since it was pinned (lock aaaa, now bbbb): every reviewed identity is void".to_owned(),
            )
            .unwrap();
        contracts
            .withhold_for_pin_mismatch(
                "d_close",
                "k.qcore".to_owned(),
                PinMismatchReason::SourceChanged,
                Some("contracts.lock".to_owned()),
                "the audited source's sites match no reviewed identity (reviewed at v1: differs in k.c)".to_owned(),
            )
            .unwrap();
        contracts
    }

    fn held(callee: &str) -> serde_json::Value {
        json!({"category": "unsupported", "description": hold_description(callee), "line": 3})
    }

    #[test]
    fn all_four_mismatch_reasons_are_named_in_deterministic_order() {
        // Recorded in reverse order, and one callee twice.
        let row = json!({"function": "w", "status": "Pending",
        "diagnostics": [
            held("d_close"),
            held("b_read"),
            held("a_open"),
            held("c_write"),
            held("d_close"),
        ]});
        let holds = row_pin_holds(&row, &contracts_with_all_four_reasons())
            .unwrap()
            .unwrap();
        let holds = holds.as_array().unwrap();
        assert_eq!(holds.len(), 4);

        assert_eq!(holds[0]["declaration"], "a_open");
        assert_eq!(holds[0]["reason"], "no-lock");
        assert_eq!(holds[0]["lock"], serde_json::Value::Null);
        assert_eq!(holds[0]["detail"], "no contracts.lock covers `k.qcore`");

        assert_eq!(holds[1]["declaration"], "b_read");
        assert_eq!(holds[1]["reason"], "not-in-lock");
        assert_eq!(holds[1]["lock"], "contracts.lock");
        assert_eq!(
            holds[1]["detail"],
            "the lock has no pinned entry for `b_read`"
        );

        assert_eq!(holds[2]["declaration"], "c_write");
        assert_eq!(holds[2]["reason"], "contract-changed");
        assert_eq!(holds[2]["lock"], "contracts.lock");
        assert!(
            holds[2]["detail"]
                .as_str()
                .unwrap()
                .contains("contract text changed")
        );

        assert_eq!(holds[3]["declaration"], "d_close");
        assert_eq!(holds[3]["reason"], "source-changed");
        assert_eq!(holds[3]["lock"], "contracts.lock");
        assert!(
            holds[3]["detail"]
                .as_str()
                .unwrap()
                .contains("differs in k.c")
        );

        for hold in holds {
            assert_eq!(hold["module"], "k.qcore");
            assert_eq!(hold["reason_code"], "contract-pin-mismatch");
        }
    }

    #[test]
    fn a_row_without_a_pin_held_call_is_unchanged() {
        let mut unit = json!({"functions": [
            {"function": "v", "status": "Unknown", "diagnostics": [
                {"category": "unsupported", "description": "call to uncontracted function `a_open`", "line": 1}]},
            {"function": "q", "status": "Safe", "diagnostics": []},
        ]});
        let before = unit.clone();
        annotate_unit(&mut unit, &contracts_with_all_four_reasons()).unwrap();
        assert_eq!(unit, before);
    }

    #[test]
    fn annotation_adds_one_member_and_changes_nothing_else() {
        let row = json!({"function": "w", "status": "Pending", "diagnostics": [held("a_open")]});
        let mut unit = json!({"status": "Pending", "functions": [row.clone()]});
        annotate_unit(&mut unit, &contracts_with_all_four_reasons()).unwrap();
        let mut annotated = unit["functions"][0].clone();
        assert!(annotated["pin_holds"].is_array());
        annotated.as_object_mut().unwrap().remove("pin_holds");
        assert_eq!(annotated, row);
        assert_eq!(unit["status"], "Pending");
    }

    #[test]
    fn a_pin_held_callee_the_environment_does_not_withhold_is_refused() {
        let row =
            json!({"function": "w", "status": "Pending", "diagnostics": [held("unknown_fn")]});
        let error = row_pin_holds(&row, &contracts_with_all_four_reasons()).unwrap_err();
        assert!(error.contains("its mismatch reason is unknown"), "{error}");
        let mut unit = json!({"functions": [row]});
        assert!(annotate_unit(&mut unit, &contracts_with_all_four_reasons()).is_err());
    }

    #[test]
    fn non_pin_hold_descriptions_are_not_treated_as_pin_holds() {
        let row = json!({"function": "w", "status": "Unknown", "diagnostics": [
            {"category": "unsupported",
             "description": format!("{} (and more)", hold_description("a_open")), "line": 1},
            {"category": "unsupported",
             "description": library_version_hold_description("a_open", "library-version-out-of-range"), "line": 2},
            {"category": "unsupported",
             "description": dependency_hold_description("a_open"), "line": 3},
            {"category": "unsupported",
             "description": qcore_c_gateway::legacy_c::hold_description("a_open"), "line": 4},
        ]});
        assert_eq!(
            row_pin_holds(&row, &contracts_with_all_four_reasons()).unwrap(),
            None
        );
    }
}
