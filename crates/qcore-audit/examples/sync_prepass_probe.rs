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

//! Card SYNC-PREPASS-WALL-TIME: a measurement and identity aid (not evidence
//! by itself). Runs the 10p/10q sync pre-pass alone over a compile database
//! under the given contract modules, times its phases (file reading, the
//! loop-owner census, the condvar/join census, the fact build) and writes
//! every site decision of both censuses (file, line, function, callee, the
//! full verdict's `Debug` text) and the resulting [`RunSyncFacts`] (every
//! discharged pair and premise) to OUT.json; no unit is analysed.
//!
//! usage: sync_prepass_probe DATABASE OUT.json NAME=MODULE.qv...
//!
//! `NAME` is the module's load name (for example
//! `fluent_bit/loop_owner.qv`). The pre-pass reads only the
//! `resource_loop_owner` and `resource_thread_sync` declarations, so the two
//! modules that declare them give it the route's obligations.

use std::collections::BTreeMap;
use std::time::Instant;

use qcore_audit::sync_prepass;

fn main() -> Result<(), String> {
    // Card RULE-SWITCH-ENTRY-POINTS: this example records no gateway rule set.
    qcore_c_gateway::gateway_rules::exit_if_unrecorded("example sync_prepass_probe");
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let [database, out, modules @ ..] = arguments.as_slice() else {
        return Err("usage: sync_prepass_probe DATABASE OUT.json NAME=MODULE.qv...".into());
    };
    let mut sources = BTreeMap::new();
    for module in modules {
        let (name, path) = module
            .split_once('=')
            .ok_or_else(|| format!("{module}: expected NAME=PATH"))?;
        let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
        sources.insert(name.to_owned(), text);
    }
    let contracts = qcore_contract::contract_loader::load_resource_contract_sources(&sources)?;
    let text = std::fs::read_to_string(database).map_err(|error| error.to_string())?;
    let entries = qcore_audit::compile_db::compile_entries(&text)?;
    let started = Instant::now();
    let detail = sync_prepass::run_detailed(&entries, &contracts)
        .ok_or("the pre-pass returned None (fail-closed)")?;
    let total = started.elapsed().as_secs_f64();
    let facts = &detail.prepass.facts;
    let record = serde_json::json!({
        "entries": entries.len(),
        "files": detail.files,
        "seconds": {
            "total": total,
            "read": detail.timings.read,
            "loop_owner_census": detail.timings.loop_owner,
            "condvar_join_census": detail.timings.condvar_join,
            "facts": detail.timings.facts,
        },
        "loop_owner_sites": &detail.loop_owner_sites,
        "thread_sync_sites": &detail.thread_sync_sites,
        "facts": {
            "loop_owner_pairs": facts.loop_owner_pairs(),
            "thread_sync_pairs": facts.thread_sync_pairs(),
            "premises": facts.premises(),
        },
    });
    std::fs::write(
        out,
        serde_json::to_vec_pretty(&record).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    println!(
        "{} entries, {} files: read {:.1} s, 10p {:.1} s, 10q {:.1} s, facts {:.1} s, total {total:.1} s; \
         {} 10p / {} 10q sites, {} / {} discharged pairs",
        entries.len(),
        detail.files,
        detail.timings.read,
        detail.timings.loop_owner,
        detail.timings.condvar_join,
        detail.timings.facts,
        detail.loop_owner_sites.len(),
        detail.thread_sync_sites.len(),
        facts.loop_owner_pairs().len(),
        facts.thread_sync_pairs().len(),
    );
    Ok(())
}
