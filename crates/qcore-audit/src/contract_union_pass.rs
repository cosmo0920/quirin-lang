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

//! Fail-closed Contract Union composition pass (`QCore.ContractUnion`) for
//! `quirin-audit`.
//!
//! Composes same-named plain custody declarations across distinct contract
//! modules or pre-loaded [`ResourceContracts`] bundles via
//! [`qcore_contract::contract_loader::load_resource_contract_sources_unioned`]
//! and [`ResourceContracts::union_functions_from`]. Any custody disagreement,
//! orthogonal facet contradiction, or empty input fails closed to
//! [`PipelineVerdict::Unknown`].

use std::collections::BTreeMap;

use qcore_contract::contract_loader::load_resource_contract_sources_unioned;
use qcore_schemas::contract::{ContractUnionConflict, ResourceContracts};
use serde::{Deserialize, Serialize};

use crate::pipeline::PipelineVerdict;

/// One fail-closed conflict encountered while unioning contract declarations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractUnionConflictRecord {
    /// Name of the conflicting function declaration.
    pub function: String,
    /// Zero-based index of the bundle that triggered the conflict, when folding
    /// pre-loaded bundles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_index: Option<usize>,
    /// Structured conflict reason from [`ResourceFunctionContract::try_union`].
    pub conflict: ContractUnionConflict,
    /// Human-readable diagnostic message.
    pub reason: String,
}

/// Serializable JSON summary of a fail-closed contract-union pass.
///
/// Verdict rule (fail-closed):
/// - [`PipelineVerdict::Safe`] only when `conflicts.is_empty()` and
///   `total_functions >= 1`.
/// - [`PipelineVerdict::Unknown`] on any conflict or empty input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractUnionReport {
    /// Total number of plain custody function contracts in the unified output.
    pub total_functions: usize,
    /// Sorted names of functions whose declarations were unioned across two or
    /// more modules or bundles.
    pub unioned_functions: Vec<String>,
    /// Conflicts recorded during union composition.
    pub conflicts: Vec<ContractUnionConflictRecord>,
    /// Four-value fail-closed verdict (`Safe` iff 0 conflicts and >=1 function;
    /// otherwise `Unknown`).
    pub verdict: PipelineVerdict,
}

impl ContractUnionReport {
    #[must_use]
    fn from_parts(
        total_functions: usize,
        unioned_functions: Vec<String>,
        conflicts: Vec<ContractUnionConflictRecord>,
    ) -> Self {
        let verdict = if conflicts.is_empty() && total_functions > 0 {
            PipelineVerdict::Safe
        } else {
            PipelineVerdict::Unknown
        };
        Self {
            total_functions,
            unioned_functions,
            conflicts,
            verdict,
        }
    }

    #[must_use]
    fn empty() -> Self {
        Self::from_parts(0, Vec::new(), Vec::new())
    }
}

/// Compose same-named plain custody declarations across contract source modules
/// via [`load_resource_contract_sources_unioned`], tracking which functions were
/// unioned from multiple modules.
///
/// Empty `sources` returns an empty [`ResourceContracts`] and a fail-closed
/// [`PipelineVerdict::Unknown`] report. Any parse error, malformed module,
/// duplicate declaration within one module, or union conflict fails closed with
/// `Err(String)`.
pub fn union_contract_sources(
    sources: &BTreeMap<String, String>,
) -> Result<(ResourceContracts, ContractUnionReport), String> {
    if sources.is_empty() {
        return Ok((ResourceContracts::default(), ContractUnionReport::empty()));
    }

    let merged = load_resource_contract_sources_unioned(sources)?;

    let mut module_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (path, source) in sources {
        let single = BTreeMap::from([(path.clone(), source.clone())]);
        let module_contracts = load_resource_contract_sources_unioned(&single)?;
        for name in module_contracts.functions().keys() {
            *module_counts.entry(name.clone()).or_insert(0) += 1;
        }
    }

    let unioned_functions: Vec<String> = module_counts
        .into_iter()
        .filter_map(|(name, count)| {
            (count >= 2 && merged.functions().contains_key(&name)).then_some(name)
        })
        .collect();
    let total_functions = merged.functions().len();
    let report = ContractUnionReport::from_parts(total_functions, unioned_functions, Vec::new());
    Ok((merged, report))
}

/// Atomically fold pre-loaded [`ResourceContracts`] bundles via
/// [`ResourceContracts::union_functions_from`].
///
/// If any bundle conflicts with the accumulated contracts, the conflicting
/// bundle performs no partial mutation on the accumulator, every conflict is
/// recorded in [`ContractUnionReport::conflicts`], and the pass returns an
/// empty [`ResourceContracts`] with [`PipelineVerdict::Unknown`] (fail-closed).
/// Empty input or bundles containing zero functions also yield
/// [`PipelineVerdict::Unknown`].
#[must_use]
pub fn union_contract_bundles(
    bundles: &[ResourceContracts],
) -> (ResourceContracts, ContractUnionReport) {
    if bundles.is_empty() {
        return (ResourceContracts::default(), ContractUnionReport::empty());
    }

    let mut acc = ResourceContracts::default();
    let mut bundle_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut conflicts: Vec<ContractUnionConflictRecord> = Vec::new();

    for (bundle_index, bundle) in bundles.iter().enumerate() {
        match acc.union_functions_from(bundle) {
            Ok(()) => {
                for name in bundle.functions().keys() {
                    *bundle_counts.entry(name.clone()).or_insert(0) += 1;
                }
            }
            Err((function, conflict)) => {
                let reason = conflict.to_string();
                conflicts.push(ContractUnionConflictRecord {
                    function,
                    bundle_index: Some(bundle_index),
                    conflict,
                    reason,
                });
            }
        }
    }

    if !conflicts.is_empty() {
        let report = ContractUnionReport::from_parts(0, Vec::new(), conflicts);
        return (ResourceContracts::default(), report);
    }

    let unioned_functions: Vec<String> = bundle_counts
        .into_iter()
        .filter_map(|(name, count)| {
            (count >= 2 && acc.functions().contains_key(&name)).then_some(name)
        })
        .collect();
    let total_functions = acc.functions().len();
    let report = ContractUnionReport::from_parts(total_functions, unioned_functions, Vec::new());
    (acc, report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qcore_schemas::contract::{
        EventRegistrationEffect, EventRegistrationOp, FieldUnchangedEffect,
        ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
    };

    const BASE_MODULE: &str = "\
module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_return_none();
};

extern fn single_helper(ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_return_none();
};
";

    const EVENT_REG_MODULE: &str = "\
module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_registered(evl, owner);
    ensures normal resource_return_none();
};
";

    const FIELD_UNCHANGED_MODULE: &str = "\
module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_field_unchanged(evl, max_events);
    ensures normal resource_return_none();
};
";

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
    fn union_sources_composes_compatible_multi_module_facets() {
        let sources = BTreeMap::from([
            ("a/base.qv".to_owned(), BASE_MODULE.to_owned()),
            ("b/events.qv".to_owned(), EVENT_REG_MODULE.to_owned()),
            ("c/fields.qv".to_owned(), FIELD_UNCHANGED_MODULE.to_owned()),
        ]);

        let (merged, report) =
            union_contract_sources(&sources).expect("compatible multi-module union must succeed");

        assert_eq!(report.verdict, PipelineVerdict::Safe);
        assert_eq!(report.total_functions, 2);
        assert_eq!(
            report.unioned_functions,
            vec!["mk_event_add_demo".to_owned()]
        );
        assert!(report.conflicts.is_empty());

        let fc = merged
            .contract("mk_event_add_demo")
            .expect("unioned function present");
        assert_eq!(fc.event_registrations.len(), 1);
        assert_eq!(fc.event_registrations[0].op, EventRegistrationOp::Register);
        assert_eq!(fc.field_unchanged.len(), 1);
        assert_eq!(fc.field_unchanged[0].field_path, vec!["max_events"]);
        assert!(merged.contract("single_helper").is_some());

        // Report must round-trip cleanly through JSON.
        let json = serde_json::to_string(&report).expect("serialize ContractUnionReport");
        let decoded: ContractUnionReport =
            serde_json::from_str(&json).expect("deserialize ContractUnionReport");
        assert_eq!(decoded, report);
    }

    #[test]
    fn union_sources_is_commutative_across_module_orderings() {
        let order_a = BTreeMap::from([
            ("a/base.qv".to_owned(), BASE_MODULE.to_owned()),
            ("b/events.qv".to_owned(), EVENT_REG_MODULE.to_owned()),
            ("c/fields.qv".to_owned(), FIELD_UNCHANGED_MODULE.to_owned()),
        ]);
        let order_b = BTreeMap::from([
            ("z/base.qv".to_owned(), BASE_MODULE.to_owned()),
            ("m/fields.qv".to_owned(), FIELD_UNCHANGED_MODULE.to_owned()),
            ("a/events.qv".to_owned(), EVENT_REG_MODULE.to_owned()),
        ]);

        let (merged_a, report_a) = union_contract_sources(&order_a).expect("order A succeeds");
        let (merged_b, report_b) = union_contract_sources(&order_b).expect("order B succeeds");

        assert_eq!(report_a, report_b);
        assert_eq!(
            merged_a.contract("mk_event_add_demo"),
            merged_b.contract("mk_event_add_demo")
        );
        assert_eq!(
            merged_a.contract("single_helper"),
            merged_b.contract("single_helper")
        );
    }

    #[test]
    fn union_sources_empty_input_is_fail_closed_unknown() {
        let (merged, report) =
            union_contract_sources(&BTreeMap::new()).expect("empty sources returns Unknown report");
        assert!(merged.functions().is_empty());
        assert_eq!(report.total_functions, 0);
        assert!(report.unioned_functions.is_empty());
        assert!(report.conflicts.is_empty());
        assert_eq!(report.verdict, PipelineVerdict::Unknown);
    }

    #[test]
    fn union_sources_rejects_conflicting_custody_and_event_facets() {
        let bad_mode = "\
module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_released(owner, nonnull);
    ensures normal resource_return_none();
};
";
        let mode_conflict = BTreeMap::from([
            ("a/base.qv".to_owned(), BASE_MODULE.to_owned()),
            ("b/bad_mode.qv".to_owned(), bad_mode.to_owned()),
        ]);
        let err = union_contract_sources(&mode_conflict)
            .expect_err("conflicting parameter custody mode must fail closed");
        assert!(err.contains("conflicting parameter custody modes"), "{err}");

        let unreg = "\
module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_unregistered(evl, owner);
    ensures normal resource_return_none();
};
";
        let ev_conflict = BTreeMap::from([
            ("a/events.qv".to_owned(), EVENT_REG_MODULE.to_owned()),
            ("b/unreg.qv".to_owned(), unreg.to_owned()),
        ]);
        let err = union_contract_sources(&ev_conflict)
            .expect_err("conflicting event registration op must fail closed");
        assert!(err.contains("conflicting event registration op"), "{err}");
    }

    #[test]
    fn union_bundles_composes_commutatively_and_tracks_unioned_functions() {
        let mut b0 = ResourceContracts::default();
        b0.insert_contract("mk_event_add_demo", borrowed_two_param());
        b0.insert_contract("single_helper", borrowed_two_param());

        let mut b1 = ResourceContracts::default();
        let mut with_reg = borrowed_two_param();
        with_reg.event_registrations.push(EventRegistrationEffect {
            loop_param: 0,
            owner_param: 1,
            op: EventRegistrationOp::Register,
        });
        b1.insert_contract("mk_event_add_demo", with_reg);

        let mut b2 = ResourceContracts::default();
        let mut with_field = borrowed_two_param();
        with_field.field_unchanged.push(FieldUnchangedEffect {
            param_index: 0,
            field_path: vec!["max_events".to_owned()],
        });
        b2.insert_contract("mk_event_add_demo", with_field);

        let (merged_fwd, report_fwd) =
            union_contract_bundles(&[b0.clone(), b1.clone(), b2.clone()]);
        let (merged_rev, report_rev) = union_contract_bundles(&[b2, b1, b0]);

        assert_eq!(report_fwd.verdict, PipelineVerdict::Safe);
        assert_eq!(report_fwd.total_functions, 2);
        assert_eq!(
            report_fwd.unioned_functions,
            vec!["mk_event_add_demo".to_owned()]
        );
        assert!(report_fwd.conflicts.is_empty());
        assert_eq!(report_fwd, report_rev);
        assert_eq!(
            merged_fwd.contract("mk_event_add_demo"),
            merged_rev.contract("mk_event_add_demo")
        );
    }

    #[test]
    fn union_bundles_empty_is_fail_closed_unknown() {
        let (merged_none, report_none) = union_contract_bundles(&[]);
        assert!(merged_none.functions().is_empty());
        assert_eq!(report_none.total_functions, 0);
        assert_eq!(report_none.verdict, PipelineVerdict::Unknown);

        let (merged_empty, report_empty) = union_contract_bundles(&[ResourceContracts::default()]);
        assert!(merged_empty.functions().is_empty());
        assert_eq!(report_empty.total_functions, 0);
        assert_eq!(report_empty.verdict, PipelineVerdict::Unknown);
    }

    #[test]
    fn union_bundles_conflict_is_fail_closed_without_partial_mutation() {
        let mut b0 = ResourceContracts::default();
        let mut reg = borrowed_two_param();
        reg.event_registrations.push(EventRegistrationEffect {
            loop_param: 0,
            owner_param: 1,
            op: EventRegistrationOp::Register,
        });
        b0.insert_contract("fn_ok", borrowed_two_param());
        b0.insert_contract("fn_ev", reg);

        let mut b1 = ResourceContracts::default();
        let mut unreg = borrowed_two_param();
        unreg.event_registrations.push(EventRegistrationEffect {
            loop_param: 0,
            owner_param: 1,
            op: EventRegistrationOp::Unregister,
        });
        b1.insert_contract("fn_extra", borrowed_two_param());
        b1.insert_contract("fn_ev", unreg);

        let (merged, report) = union_contract_bundles(&[b0.clone(), b1.clone()]);
        assert_eq!(report.verdict, PipelineVerdict::Unknown);
        assert_eq!(report.total_functions, 0);
        assert!(report.unioned_functions.is_empty());
        assert_eq!(report.conflicts.len(), 1);
        assert_eq!(report.conflicts[0].function, "fn_ev");
        assert_eq!(report.conflicts[0].bundle_index, Some(1));
        assert_eq!(
            report.conflicts[0].conflict,
            ContractUnionConflict::EventRegistrationConflict {
                loop_param: 0,
                owner_param: 1,
            }
        );
        assert!(merged.functions().is_empty());

        // Reversed order must also fail closed with no partial output.
        let (merged_rev, report_rev) = union_contract_bundles(&[b1, b0]);
        assert_eq!(report_rev.verdict, PipelineVerdict::Unknown);
        assert_eq!(report_rev.conflicts.len(), 1);
        assert_eq!(report_rev.conflicts[0].function, "fn_ev");
        assert!(merged_rev.functions().is_empty());
    }

    #[test]
    fn union_bundles_parameter_mode_mismatch_reports_structured_conflict() {
        let mut b0 = ResourceContracts::default();
        b0.insert_contract("fn_custody", borrowed_two_param());

        let mut b1 = ResourceContracts::default();
        b1.insert_contract(
            "fn_custody",
            ResourceFunctionContract::new(
                [
                    ResourceParameterMode::Borrowed,
                    ResourceParameterMode::Released { nullable: false },
                ],
                ResourceReturnMode::None,
            ),
        );

        let (merged, report) = union_contract_bundles(&[b0, b1]);
        assert_eq!(report.verdict, PipelineVerdict::Unknown);
        assert!(merged.functions().is_empty());
        assert_eq!(report.conflicts.len(), 1);
        assert_eq!(report.conflicts[0].function, "fn_custody");
        assert_eq!(
            report.conflicts[0].conflict,
            ContractUnionConflict::ParameterModeMismatch
        );
        assert!(
            report.conflicts[0]
                .reason
                .contains("conflicting parameter custody modes")
        );
    }
}
