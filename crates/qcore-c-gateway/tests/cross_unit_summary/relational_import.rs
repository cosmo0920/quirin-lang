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

//! Card **CROSS-UNIT-RELATIONAL-IMPORT** (rule 4c, amended), probe at base.
//!
//! Three homes whose summary is a relational disposition rather than a W4
//! record, each under one environment and one set of build inputs:
//!
//! * the review's acceptance case 3 wrapper (rule 12s forwarding,
//!   [`SETTER`]);
//! * an exit-specific helper (rule 11r, [`EXIT_HOME`]);
//! * an exit-specific out-slot helper whose relation rests on rule 11r(7)'s
//!   `effective-type:` premise ([`PREMISED_HOME`]).
//!
//! Every fixture is model-independent: sizes are spelled `__SIZE_TYPE__`,
//! the only scalar out formal is `unsigned int` (32 bits under LP64 and
//! LLP64 alike), and no `long` appears at a contract position.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, ResourceContracts, UnrestrictedLegacyResult,
    analyze_prepared_translation_unit_with_cross_unit, export_cross_unit_homes,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::obligation_carry::{
    NULLABLE_LEAF, PRELUDE, SETTER, WRAPPER, WRAPPER_PROTOTYPE, caller, chain_environment, row,
    unit,
};

/// Rule 11r's exit-specific shape over the chain's array: released on 0,
/// borrowed on -1.
const EXIT_HOME: &str = "int ctr_release_if(struct cfl_array *array, int done)\n\
{ if (done) { cfl_array_destroy(array); return 0; } return -1; }\n";

const EXIT_PROTOTYPE: &str = "int ctr_release_if(struct cfl_array *array, int done);\n";

const EXIT: &str = "ctr_release_if";

/// Its caller: the array is destroyed only where the helper kept it.
const EXIT_CALLER: &str = "int caller(void)\n\
{ struct cfl_array *array = cfl_array_create(4); if (array == 0) { return -1; } \
if (ctr_release_if(array, 1) != 0) { cfl_array_destroy(array); return -1; } return 0; }\n";

/// Rule 11r(7)'s premised shape (chunkio's `cio_utils_read_file`): a pointer
/// out slot written before a store through a second, `unsigned int` out
/// formal.
const PREMISED_CONTRACTS: &str = "module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8> contract { requires resource_contract_v1; \
ensures normal resource_borrowed(n); ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit contract { requires resource_contract_v1; \
ensures normal resource_released(p, nullable); ensures normal resource_return_none(); };\n";

const PREMISED_PRELUDE: &str =
    "char *x_alloc(__SIZE_TYPE__ n);\nvoid x_free(void *p);\ntypedef unsigned int x_size_t;\n";

/// Rule 11r(7) reads a line holding exactly one write, so each statement
/// has its own line.
const PREMISED_HOME: &str = "int x_read(char **buf, x_size_t *size)\n{\n char *data;\n \
data = x_alloc(8);\n if (!data) {\n return -1;\n }\n *buf = data;\n *size = 8;\n return 0;\n}\n";

const PREMISED_PROTOTYPE: &str = "int x_read(char **buf, x_size_t *size);\n";

const PREMISED: &str = "x_read";

const PREMISED_CALLER: &str = "int caller(void)\n\
{ char *b; x_size_t n; if (x_read(&b, &n) != 0) return -1; x_free(b); return 0; }\n";

pub(super) const PREMISE: &str = "11r:effective-type: a non-character integer or enumeration \
store through another out formal does not modify a pointer out slot (C11 6.5p7)";

fn premised_environment() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "premised.qv".to_owned(),
        PREMISED_CONTRACTS.to_owned(),
    )]))
    .expect("premised declarations")
}

/// One caller of a home, in the local variant (the home defined in the
/// caller's unit) and the cross-unit variant (only its prototype), with
/// whether it validates: the unchecked chain caller never does, because the
/// wrapper's `nonnull` requirement is not widened.
pub(super) struct Caller {
    pub(super) local: String,
    pub(super) cross: String,
    pub(super) validates: bool,
}

/// One relational home: its name, environment, home unit, its row's
/// premises and its callers.
pub(super) struct Home {
    pub(super) name: &'static str,
    pub(super) environment: ResourceContracts,
    pub(super) home: String,
    pub(super) premises: Vec<String>,
    pub(super) callers: Vec<Caller>,
}

/// The three homes, each under one environment and one set of build inputs.
pub(super) fn homes() -> Vec<Home> {
    vec![
        Home {
            name: SETTER,
            environment: chain_environment(),
            home: format!("{PRELUDE}{WRAPPER}"),
            premises: Vec::new(),
            callers: [true, false]
                .into_iter()
                .map(|checked| {
                    let body = caller("ctr_span_set_attribute_array(span, key, array)", checked);
                    Caller {
                        local: format!("{PRELUDE}{WRAPPER}{body}"),
                        cross: format!("{PRELUDE}{WRAPPER_PROTOTYPE}{body}"),
                        validates: checked,
                    }
                })
                .collect(),
        },
        Home {
            name: EXIT,
            environment: chain_environment(),
            home: format!("{PRELUDE}{EXIT_HOME}"),
            premises: Vec::new(),
            callers: vec![Caller {
                local: format!("{PRELUDE}{EXIT_HOME}{EXIT_CALLER}"),
                cross: format!("{PRELUDE}{EXIT_PROTOTYPE}{EXIT_CALLER}"),
                validates: true,
            }],
        },
        Home {
            name: PREMISED,
            environment: premised_environment(),
            home: format!("{PREMISED_PRELUDE}{PREMISED_HOME}"),
            premises: vec![PREMISE.to_owned()],
            callers: vec![Caller {
                local: format!("{PREMISED_PRELUDE}{PREMISED_HOME}{PREMISED_CALLER}"),
                cross: format!("{PREMISED_PRELUDE}{PREMISED_PROTOTYPE}{PREMISED_CALLER}"),
                validates: true,
            }],
        },
    ]
}

/// The caller row's status, premises and leaves in `source`.
pub(super) fn caller_row(
    source: &str,
    environment: &ResourceContracts,
    homes: &[qcore_c_gateway::legacy_c::CrossUnitHomeEvidence],
) -> (AnalysisStatus, Vec<String>, String) {
    let result = analyze_prepared_translation_unit_with_cross_unit(
        &unit(source),
        "caller",
        environment,
        homes,
    )
    .expect("caller unit");
    row(&result, "caller")
}

/// The local variant: a validating caller is `Safe` resting on the home's
/// premises; the unchecked chain caller is `Unknown` at the wrapper's
/// non-null requirement.
pub(super) fn assert_local(
    home: &Home,
    caller: &Caller,
    measured: &(AnalysisStatus, Vec<String>, String),
) {
    let (status, premises, leaves) = measured;
    if caller.validates {
        assert_eq!(
            (*status, premises.clone()),
            (AnalysisStatus::Safe, home.premises.clone()),
            "{}: {leaves}",
            home.name
        );
    } else {
        assert_eq!(*status, AnalysisStatus::Unknown, "{}: {leaves}", home.name);
        assert!(leaves.contains(NULLABLE_LEAF), "{}: {leaves}", home.name);
    }
}

/// Probe at base: each home row is `Safe` (resting on rule 11r(7)'s premise
/// for the premised one), has no W4 record and exports nothing. The local
/// variant decides each caller; the cross-unit variant leaves every caller
/// `Unknown` (the call is uncontracted).
#[test]
fn a_relational_home_has_no_export_at_base() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    for home in homes() {
        let prepared = unit(&home.home);
        let result = analyze_prepared_translation_unit_with_cross_unit(
            &prepared,
            home.name,
            &home.environment,
            &[],
        )
        .expect("home unit");
        let (status, premises, leaves) = row(&result, home.name);
        assert_eq!(
            (status, premises),
            (AnalysisStatus::Safe, home.premises.clone()),
            "{}: {leaves}",
            home.name
        );
        let UnrestrictedLegacyResult::Safe(certificate) = &result else {
            panic!("{}: home unit not Safe: {result:?}", home.name);
        };
        assert!(
            certificate
                .summaries
                .iter()
                .all(|record| record.function != home.name),
            "{}: the home has a W4 record",
            home.name
        );
        let exports = export_cross_unit_homes(
            &prepared,
            &home.environment,
            &BTreeSet::from([home.name.to_owned()]),
            &"a".repeat(64),
        )
        .expect("home export");
        assert!(exports.is_empty(), "{}: {exports:?}", home.name);
        for caller in &home.callers {
            assert_local(
                &home,
                caller,
                &caller_row(&caller.local, &home.environment, &[]),
            );
            let (status, _, leaves) = caller_row(&caller.cross, &home.environment, &[]);
            assert_eq!(status, AnalysisStatus::Unknown, "{}: {leaves}", home.name);
            assert!(!leaves.contains(NULLABLE_LEAF), "{}: {leaves}", home.name);
        }
    }
}
