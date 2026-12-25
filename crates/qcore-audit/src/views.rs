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

//! `quirin-audit views` — declarative multi-module contract view verification
//! and `providers/contract-views.lock` maintenance.
//!
//! Checks every multi-module declaration across the contract corpus against
//! both declarative `quant #view_of <module>;` clauses in `.qv` files and
//! `qcore_contract::contract_views::REGISTERED_RELATIONS`.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use qcore_contract::contract_views::{
    REGISTERED_RELATIONS, format_views_lock, generate_views_lock, read_corpus, verify_views_lock,
};
use quirin_audit_plugin::tool_checkout::accept_default;

pub const USAGE: &str = "quirin-audit views (--check | --sync) [--corpus FILE] [--lock FILE]";

pub fn main(args: Vec<String>) -> ExitCode {
    match run(args) {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("quirin-audit views: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<String, String> {
    let mut mode: Option<&str> = None;
    let mut corpus_path = None;
    let mut lock_path = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--check" => {
                if mode.is_some() {
                    return Err(format!(
                        "specify exactly one of --check or --sync\nusage: {USAGE}"
                    ));
                }
                mode = Some("check");
                idx += 1;
            }
            "--sync" => {
                if mode.is_some() {
                    return Err(format!(
                        "specify exactly one of --check or --sync\nusage: {USAGE}"
                    ));
                }
                mode = Some("sync");
                idx += 1;
            }
            "--corpus" => {
                let value = args
                    .get(idx + 1)
                    .ok_or_else(|| format!("missing value for --corpus\nusage: {USAGE}"))?;
                corpus_path = Some(PathBuf::from(value));
                idx += 2;
            }
            "--lock" => {
                let value = args
                    .get(idx + 1)
                    .ok_or_else(|| format!("missing value for --lock\nusage: {USAGE}"))?;
                lock_path = Some(PathBuf::from(value));
                idx += 2;
            }
            other => {
                return Err(format!("unknown argument `{other}`\nusage: {USAGE}"));
            }
        }
    }
    let Some(mode) = mode else {
        return Err(format!("missing --check or --sync\nusage: {USAGE}"));
    };

    if corpus_path.is_none() || lock_path.is_none() {
        // Only the tool's own repository supplies a file nobody named.
        let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
        accept_default(&cwd, "--corpus FILE and --lock FILE")?;
    }
    let corpus_path = corpus_path.unwrap_or_else(|| PathBuf::from("contract/corpus.json"));
    let lock_path = lock_path.unwrap_or_else(|| PathBuf::from("providers/contract-views.lock"));

    let modules = read_corpus(&corpus_path)?;
    match mode {
        "sync" => {
            let (_report, lock) = generate_views_lock(&modules, REGISTERED_RELATIONS)
                .map_err(|errors| errors.join("\n"))?;
            let rendered = format_views_lock(&lock)?;
            if let Some(parent) = lock_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::write(&lock_path, &rendered)
                .map_err(|error| format!("write {}: {error}", lock_path.display()))?;
            Ok(format!(
                "views: synced {} ({} multi-module functions, {} checked relations)",
                lock_path.display(),
                lock.multi_module_functions,
                lock.relation_count
            ))
        }
        "check" => {
            let lock_text = fs::read_to_string(&lock_path).map_err(|error| {
                format!(
                    "read {}: {error}; run `quirin-audit views --sync`",
                    lock_path.display()
                )
            })?;
            let report = verify_views_lock(&modules, REGISTERED_RELATIONS, &lock_text)
                .map_err(|errors| errors.join("\n"))?;
            Ok(format!(
                "views: verified {} ({} multi-module functions, {} checked relations)",
                lock_path.display(),
                report.census.len(),
                report.relations.len()
            ))
        }
        _ => unreachable!(),
    }
}
