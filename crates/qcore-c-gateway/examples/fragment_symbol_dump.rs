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

//! Card **FRAGMENT-SYMBOL-TABLE**: print the symbol tables of a fragments
//! directory (`quirin-audit extract --out-dir DIR`) as one JSON object per
//! unit. Usage: `cargo run -p qcore-c-gateway --example fragment_symbol_dump
//! -- DIR`.

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::BinaryFragmentStore;

fn main() -> Result<(), String> {
    qcore_c_gateway::gateway_rules::exit_if_unrecorded("example fragment_symbol_dump");
    let directory = std::env::args()
        .nth(1)
        .ok_or("usage: fragment_symbol_dump FRAGMENTS_DIR")?;
    let store = BinaryFragmentStore::new(directory, MAX_OBJECT_BYTES)?;
    for id in store.list_manifests()? {
        let manifest = store.read_manifest(&id)?;
        let functions: Vec<_> = manifest
            .functions
            .iter()
            .map(|entry| {
                serde_json::json!({
                    "function": entry.function,
                    "direct_callees": entry.direct_callees,
                    "symbols": entry.symbols,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({
                "unit": manifest.unit_identity.unit_label,
                "functions": functions,
                "unit_symbols": manifest.unit_symbols,
            })
        );
    }
    Ok(())
}
