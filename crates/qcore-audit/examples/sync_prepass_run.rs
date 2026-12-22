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

//! Card SYNC-PREPASS-WALL-TIME (remainder): a measurement aid (not evidence by
//! itself). Runs the 10p/10q sync pre-pass alone (`sync_prepass::run_for_entries`)
//! over a compile database, under exactly the contract modules named, and
//! prints its time, its facts, its budget cuts and this process's own peak
//! resident set, apart from the member pre-pass; no unit is analysed.
//!
//! usage: sync_prepass_run DATABASE MODULE.qv...

fn status_kib(name: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with(name))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn main() -> Result<(), String> {
    qcore_c_gateway::gateway_rules::exit_if_unrecorded("example sync_prepass_run");
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let [database, modules @ ..] = arguments.as_slice() else {
        return Err("usage: sync_prepass_run DATABASE MODULE.qv...".into());
    };
    let read = |path: &String| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    let entries = qcore_audit::compile_db::compile_entries(&read(database)?)?;
    let sources = modules
        .iter()
        .map(|path| Ok((path.clone(), read(path)?)))
        .collect::<Result<std::collections::BTreeMap<_, _>, String>>()?;
    let contracts = qcore_contract::contract_loader::load_resource_contract_sources(&sources)?;
    let before = status_kib("VmHWM:");
    let started = std::time::Instant::now();
    let prepass = qcore_audit::sync_prepass::run_for_entries(&entries, &contracts)
        .ok_or("the pre-pass did not run")?;
    println!(
        "{}",
        serde_json::json!({
            "entries": entries.len(),
            "seconds": started.elapsed().as_secs_f64(),
            "peak_rss_kib_before": before,
            "peak_rss_kib": status_kib("VmHWM:"),
            "rss_kib_after": status_kib("VmRSS:"),
            "path_cuts": format!("{:?}", prepass.path_cuts),
            "loop_owner_sites": prepass.loop_owner_sites,
            "thread_sync_sites": prepass.thread_sync_sites,
            "loop_owner_pairs": prepass.facts.loop_owner_pairs(),
            "thread_sync_pairs": prepass.facts.thread_sync_pairs(),
        })
    );
    Ok(())
}
