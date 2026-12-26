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

//! Card CONTRACT-PIN-PER-PLATFORM: the contract evaluation alone, per target.
//!
//! ```text
//! cargo run -p qcore-audit --example contract_standing_by_target -- SOURCE_ROOT [MANIFEST]
//! ```
//!
//! Loads the contract manifest (default `cycle19-resource-contracts.json`),
//! compares every pin with `SOURCE_ROOT` as an audit does, and prints one
//! line per name and target: `TARGET NAME in-force CONTRACT` or `TARGET NAME
//! REASON DETAIL`. A name in neither is without a contract there. No unit is analysed.

use std::path::PathBuf;

use qcore_audit::contract_revision::{ModuleOwners, apply_pins};
use qcore_contract::contract_loader::{check_source_assumptions, load_resource_contract_manifest};

fn main() -> Result<(), String> {
    // Card RULE-SWITCH-ENTRY-POINTS: this example records no gateway rule set.
    qcore_c_gateway::gateway_rules::exit_if_unrecorded("example contract_standing_by_target");
    let mut arguments = std::env::args().skip(1);
    let root = PathBuf::from(arguments.next().ok_or("a source root is needed")?);
    let manifest = PathBuf::from(
        arguments
            .next()
            .unwrap_or_else(|| "cycle19-resource-contracts.json".to_owned()),
    );
    let text = std::fs::read_to_string(&manifest).map_err(|error| error.to_string())?;
    let mut contracts = load_resource_contract_manifest(&manifest)?;
    apply_pins(
        &mut contracts,
        &ModuleOwners::for_manifest(&manifest, &text)?,
        &root,
    )?;
    for (target, triple) in [
        ("linux", "x86_64-pc-linux-gnu"),
        ("windows", "x86_64-pc-windows-msvc"),
    ] {
        let environment = contracts.specialize_for_target(triple);
        check_source_assumptions(&environment)?;
        for (name, contract) in environment.functions() {
            let contract = serde_json::to_string(contract).map_err(|error| error.to_string())?;
            println!("{target} {name} in-force {contract}");
        }
        for name in environment.relational().keys() {
            println!("{target} {name} in-force return-code disposition");
        }
        for name in environment.retaining().keys() {
            println!("{target} {name} in-force retention clauses");
        }
        for (name, withheld) in environment.pin_mismatch() {
            println!(
                "{target} {name} {} {}",
                withheld.reason.as_str(),
                withheld.detail
            );
        }
    }
    Ok(())
}
