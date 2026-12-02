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

//! Card **CROSS-UNIT-RELATIONAL-IMPORT** (rule 4c, amended): a home whose
//! summary is a validated relational disposition (rule 11r's exit-specific
//! route or rule 12s's forwarding route) rather than a W4 record.
//!
//! [`inferred`] reads, after a unit's derivation, the dispositions the
//! derivation itself inferred and validated (never a declared one, never a
//! withdrawn one), each with the premises the unit's frame attributed to its
//! name. The census ([`census`], behind the off-by-default
//! `relational-home-census` feature) records them; it moves no verdict.

use std::collections::BTreeMap;

use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::relational_post::{RelationalContract, RelationalOrigin};

use crate::arm_obligations::Carried;

/// The dispositions a unit's derivation inferred, keyed by name, each with
/// the premises its frame attributed to the name.
pub(crate) type Inferred = BTreeMap<String, (RelationalContract, Carried)>;

/// The validated, in-force dispositions `derived` holds that `input` did
/// not: inferred by this derivation, not withdrawn, and with no declaration
/// of the name in the input environment.
pub(crate) fn inferred(
    input: &ResourceContracts,
    derived: &ResourceContracts,
    declarations: &BTreeMap<String, Carried>,
) -> Inferred {
    derived
        .relational()
        .iter()
        .filter(|(name, contract)| {
            contract.origin == RelationalOrigin::InferredValidated
                && contract.withdrawn.is_none()
                && !input.holds_name(name)
        })
        .map(|(name, contract)| {
            (
                name.clone(),
                (
                    contract.clone(),
                    declarations.get(name).cloned().unwrap_or_default(),
                ),
            )
        })
        .collect()
}

/// The census stream's environment variable.
#[cfg(feature = "relational-home-census")]
pub const RELATIONAL_HOME_CENSUS_PATH: &str = "QCORE_RELATIONAL_HOME_CENSUS";

/// Card CROSS-UNIT-RELATIONAL-IMPORT census (measurement only): one JSON
/// line per inferred disposition of a selected definition, with its route
/// (`forwarded` when the body returns a call, rule 12s; `exit_specific`
/// otherwise, rule 11r), its class count, the row's status and premises,
/// and whether the name has internal linkage (no export is possible).
#[cfg(feature = "relational-home-census")]
pub(crate) fn census(
    source: &str,
    tokens: &[crate::legacy_c::Token],
    inferred: &Inferred,
    functions: &BTreeMap<String, crate::legacy_c::LegacyFunctionSummary>,
) {
    use std::io::Write;
    static STREAM: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
    let Some(path) = std::env::var_os(RELATIONAL_HOME_CENSUS_PATH) else {
        return;
    };
    let unit = qcore_schemas::sha256_hex(source.as_bytes());
    let mut stream = STREAM.lock().unwrap_or_else(|error| error.into_inner());
    if stream.is_none() {
        *stream = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok();
    }
    let Some(file) = stream.as_mut() else {
        return;
    };
    for (name, (contract, carried)) in inferred {
        let Some(row) = functions.get(name) else {
            continue;
        };
        let forwarded = crate::legacy_c::find_function_body(tokens, name)
            .and_then(|(open, _)| {
                crate::legacy_c::matching(tokens, open, "{", "}").map(|close| &tokens[open..close])
            })
            .is_some_and(returns_a_call);
        let record = serde_json::json!({
            "unit": unit,
            "function": name,
            "route": if forwarded { "forwarded" } else { "exit_specific" },
            "classes": contract.classes.len(),
            "status": format!("{:?}", row.status),
            "diagnostics": row.diagnostics.len(),
            "row_premises": row.rule_obligations.premises.iter()
                .map(|carriage| format!("{}:{}", carriage.rule, carriage.name))
                .collect::<Vec<_>>(),
            "declaration_premises": carried.premises.iter()
                .map(|carriage| format!("{}:{}", carriage.rule, carriage.name))
                .collect::<Vec<_>>(),
            "declaration_open": carried.open.len(),
            "internal_linkage": crate::legacy_c::callee_scope::has_internal_linkage(tokens, name),
        });
        let _ = writeln!(file, "{record}");
    }
}

/// Whether a body returns a call (`return NAME (`).
#[cfg(feature = "relational-home-census")]
fn returns_a_call(body: &[crate::legacy_c::Token]) -> bool {
    body.windows(3).any(|window| {
        window[0].text == "return"
            && window[1]
                .text
                .bytes()
                .next()
                .is_some_and(|byte| byte == b'_' || byte.is_ascii_alphabetic())
            && window[2].text == "("
    })
}
