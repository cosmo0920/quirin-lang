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

//! Card SYNC-PREPASS-WALL-TIME (remainder): run the condvar/join census over
//! every source of one compile database under given path budgets, and print
//! what the budgets cut together with every decision, so that two budgets can
//! be compared.
//!
//! ```text
//! cargo run --release -p quirin-source-analysis --example condvar_path_budgets -- \
//!     --thread-sync-module=…/libc/pthread_sync.qv [--lifecycle-module=…] \
//!     [--root-steps=N] [--entry-steps=N] [--paths=N] [--entries=N] DATABASE
//! ```
//!
//! The files are exactly those `qcore_audit::sync_prepass` reads (each
//! database entry's source once, in database order; `--entries` keeps the
//! first N entries). Omitted budgets are the production ones. The peak
//! resident set is this process's own. Run a raised budget under a memory
//! cap: a complete reading has no useful bound. Read-only.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use qcore_c_gateway::condvar_census::PathBudgets;
use qcore_c_gateway::sync_run_facts::RunSyncFacts;
use qcore_c_gateway::thread_entry_census::CensusFile;
use qcore_contract::contract_loader::{lifecycle_obligations, load_resource_contract_sources};
use quirin_source_analysis::condvar_join_census::{
    census_budgeted, fluent_bit_sync_with_contracts,
};
use quirin_source_analysis::lifecycle_census::{FLUENT_BIT_LIFECYCLE_CREATORS, roles};
use quirin_source_analysis::loop_owner_census::FLUENT_BIT_HOPS;

fn peak_rss_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn main() {
    qcore_c_gateway::gateway_rules::exit_if_unrecorded("example condvar_path_budgets");
    let mut options: BTreeMap<String, String> = BTreeMap::new();
    let mut plain = Vec::new();
    for argument in std::env::args().skip(1) {
        match argument
            .strip_prefix("--")
            .and_then(|rest| rest.split_once('='))
        {
            Some((name, value)) => {
                options.insert(name.to_owned(), value.to_owned());
            }
            None => plain.push(argument),
        }
    }
    let ([database], Some(module)) = (plain.as_slice(), options.get("thread-sync-module")) else {
        eprintln!("usage: condvar_path_budgets --thread-sync-module=MODULE [OPTIONS] DATABASE");
        std::process::exit(2);
    };
    let number = |name: &str, default: usize| {
        options
            .get(name)
            .map_or(default, |value| value.parse().expect("a number"))
    };
    let production = PathBudgets::default();
    let budgets = PathBudgets {
        root_steps: number("root-steps", production.root_steps),
        entry_steps: number("entry-steps", production.entry_steps),
        paths: number("paths", production.paths),
    };
    let no_return_contracts = options.get("no-return-module").map(|path| {
        let text = std::fs::read_to_string(path).expect("no-return module");
        load_resource_contract_sources(&BTreeMap::from([(path.clone(), text)]))
            .expect("no-return module loads")
    });
    let sync = fluent_bit_sync_with_contracts(
        module,
        &std::fs::read_to_string(module).expect("thread-sync module"),
        no_return_contracts.as_ref(),
    )
    .expect("the thread-sync roles bind");
    let lifecycle = options.get("lifecycle-module").map(|path| {
        let text = std::fs::read_to_string(path).expect("lifecycle module");
        let declared = lifecycle_obligations(&BTreeMap::from([(path.clone(), text)]))
            .expect("the lifecycle obligations load");
        roles(&declared, FLUENT_BIT_LIFECYCLE_CREATORS)
    });
    let entries: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(database).expect("database"))
            .expect("a compile database");
    let mut seen = BTreeSet::new();
    let mut files = Vec::new();
    for entry in entries.iter().take(number("entries", usize::MAX)) {
        let text = |name: &str| entry[name].as_str().expect("a database field");
        let path = Path::new(text("directory")).join(text("file"));
        let key = path.to_string_lossy().into_owned();
        if seen.insert(key.clone()) {
            let text = std::fs::read_to_string(&path).expect("a UTF-8 source");
            files.push(CensusFile { path: key, text });
        }
    }
    let started = std::time::Instant::now();
    let census = census_budgeted(&files, &FLUENT_BIT_HOPS, &sync, lifecycle.as_ref(), budgets);
    let seconds = started.elapsed().as_secs_f64();
    let facts = RunSyncFacts::from_verdicts([], census.site_decisions(), []);
    let report = serde_json::json!({
        "budgets": format!("{budgets:?}"),
        "files": files.len(),
        "seconds": seconds,
        "peak_rss_kib": peak_rss_kib(),
        "cuts": census.reading.cuts.iter().map(|cut| format!("{cut:?}")).collect::<Vec<_>>(),
        "thread_sync_pairs": facts.thread_sync_pairs(),
        "sites": census.sites.iter().map(|site| format!(
            "{}:{} {} {} [{}] {:?}", site.file, site.line, site.function, site.callee, site.kind, site.verdict
        )).collect::<Vec<_>>(),
        "releases": census.releases.iter().map(|release| (format!(
            "{} {}:{} {} {}", release.reading.root, release.reading.file, release.reading.line,
            release.reading.function, release.reading.what,
        ), serde_json::json!({
            "verdict": release.verdict.label(),
            "detail": format!("{:?}", release.verdict),
            "split": release.lifecycle_split.as_ref().map(|split| format!("{:?}", split.conforming_verdict.as_ref().map(|v| v.label()))),
            "live": format!("{:?}", release.reading.live),
        }))).collect::<BTreeMap<_, _>>(),
        "entry_exits": census.reading.entry_exits.iter().map(|(entry, exit)| (entry, serde_json::json!({
            "unresolved": exit.unresolved, "live": format!("{:?}", exit.live),
        }))).collect::<BTreeMap<_, _>>(),
        "lifecycle": census.lifecycle.as_ref().map(|lifecycle| serde_json::json!({
            "status": format!("{:?}", lifecycle.status),
            "calls": lifecycle.calls.iter().map(|call| format!(
                "{} {}:{} {} states {:?} violations {:?} undetermined {}", call.reading.root,
                call.reading.file, call.reading.line, call.reading.callee, call.states,
                call.violations, call.undetermined,
            )).collect::<Vec<_>>(),
        })),
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("a report")
    );
}
