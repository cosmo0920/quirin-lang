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

//! Linker-like two-stage CLI for `quirin-audit`:
//!
//! 1. `quirin-audit extract --out-dir DIR [--compile-db PATH] [FILE.c...]`
//!    Extracts each translation unit one-by-one into content-addressed binary
//!    `.qc` function fragments (`postcard` container) and compact binary unit
//!    manifests, immediately dropping each TU's Clang AST and preprocessed text
//!    before advancing to the next TU.
//! 2. `quirin-audit link-audit --fragments-dir DIR [--contracts MANIFEST] [--link-map PATH] [--report PATH]`
//!    Reads only the binary manifests to build an SCC call-graph plan, audits
//!    one SCC at a time (loading and immediately dropping only that SCC's `.qc`
//!    fragments), and performs surgical caller-only relinking when a body
//!    refutes its declared contract.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{
    BinaryFragmentStore, extract_prepared_unit, extract_source_unit,
};
use qcore_c_gateway::function_linker::{ExternalLinkPremise, LinkAuditReport, link_audit};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CCompilerDialect, CSourceInput, LegacyFunctionScope,
    prepare_translation_unit,
};
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::verdict::Verdict;

use crate::compile_db::{compile_entries, compiler_options};

pub const EXTRACT_USAGE: &str = "quirin-audit extract --out-dir DIR [--compile-db PATH] [--contracts MANIFEST] [--verbose] [FILE.c...]";
pub const LINK_AUDIT_USAGE: &str = "quirin-audit link-audit --fragments-dir DIR [--contracts MANIFEST] [--link-map PATH] [--report PATH] [--verbose]";

pub fn main_extract(args: Vec<String>) -> ExitCode {
    match run_extract(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("quirin-audit extract: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn main_link_audit(args: Vec<String>) -> ExitCode {
    match run_link_audit(&args) {
        Ok(report) => {
            if report.verdict == Verdict::Safe {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("quirin-audit link-audit: {error}");
            ExitCode::FAILURE
        }
    }
}

pub fn run_extract(args: &[String]) -> Result<(), String> {
    let mut out_dir: Option<PathBuf> = None;
    let mut compile_db: Option<PathBuf> = None;
    let mut contracts_path: Option<PathBuf> = None;
    let mut verbose = false;
    let mut files: Vec<PathBuf> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" => {
                i += 1;
                out_dir = Some(PathBuf::from(
                    args.get(i).ok_or("--out-dir requires a path")?,
                ));
            }
            "--compile-db" => {
                i += 1;
                compile_db = Some(PathBuf::from(
                    args.get(i).ok_or("--compile-db requires a path")?,
                ));
            }
            "--contracts" => {
                i += 1;
                contracts_path = Some(PathBuf::from(
                    args.get(i).ok_or("--contracts requires a path")?,
                ));
            }
            "--verbose" | "-v" => {
                verbose = true;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option `{flag}`\nusage: {EXTRACT_USAGE}"));
            }
            file => files.push(PathBuf::from(file)),
        }
        i += 1;
    }

    let out_dir = out_dir.ok_or_else(|| format!("missing --out-dir\nusage: {EXTRACT_USAGE}"))?;
    if compile_db.is_none() && files.is_empty() {
        return Err(format!(
            "provide --compile-db PATH or at least one C source file\nusage: {EXTRACT_USAGE}"
        ));
    }

    let contracts = load_contracts(contracts_path.as_deref())?;
    let store = BinaryFragmentStore::new(&out_dir, MAX_OBJECT_BYTES)?;

    let mut total_units = 0usize;
    let mut total_functions = 0usize;
    let mut total_bytes = 0u64;

    if let Some(db_path) = compile_db {
        let db_text =
            fs::read_to_string(&db_path).map_err(|e| format!("{}: {e}", db_path.display()))?;
        let entries = compile_entries(&db_text)?;
        for entry in entries {
            let source = fs::read_to_string(&entry.file)
                .map_err(|e| format!("{}: {e}", entry.file.display()))?;
            let opts = compiler_options(&entry)?;
            let spelled = entry.file.to_string_lossy().into_owned();
            let task_digest = qcore_schemas::sha256_hex(
                format!(
                    "{}\0{}\0{:?}\0{:?}\0{:?}\0{:?}",
                    spelled,
                    entry.directory.display(),
                    opts.dialect,
                    opts.include_paths,
                    opts.definitions,
                    opts.preprocessor_options,
                )
                .as_bytes(),
            );
            let unit = C11TranslationUnit {
                source: &source,
                include_paths: opts.include_paths,
                definitions: opts.definitions,
                preprocessor_options: opts.preprocessor_options,
                dialect: opts.dialect,
                input: CSourceInput::DeclaredFile {
                    spelled: spelled.clone(),
                    directory: entry.directory.clone(),
                },
                function_scope: LegacyFunctionScope::default(),
            };
            let prepared = prepare_translation_unit(&unit);
            // Consumes `prepared` and drops Clang AST/preprocessed source immediately.
            let receipt = crate::parallel::scoped_work(|| {
                extract_prepared_unit(&store, prepared, spelled.clone(), task_digest, &contracts)
            })?;
            if verbose {
                eprintln!(
                    "[extract] {spelled}: {} function(s), {} binary .qc byte(s)",
                    receipt.function_count, receipt.total_fragment_bytes
                );
            }
            total_units += 1;
            total_functions += receipt.function_count;
            total_bytes = total_bytes.saturating_add(receipt.total_fragment_bytes);
            drop(source);
        }
    }

    for file in files {
        let source = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let label = file.to_string_lossy().into_owned();
        let receipt = extract_source_unit(
            &store,
            label.clone(),
            label.clone(),
            &source,
            CCompilerDialect::C11,
            &contracts,
        )?;
        if verbose {
            eprintln!(
                "[extract] {label}: {} function(s), {} binary .qc byte(s)",
                receipt.function_count, receipt.total_fragment_bytes
            );
        }
        total_units += 1;
        total_functions += receipt.function_count;
        total_bytes = total_bytes.saturating_add(receipt.total_fragment_bytes);
        drop(source);
    }

    println!(
        "extracted {total_units} unit(s), {total_functions} function fragment(s), {total_bytes} binary .qc byte(s) into {}",
        out_dir.display()
    );
    Ok(())
}

pub fn run_link_audit(args: &[String]) -> Result<LinkAuditReport, String> {
    let mut fragments_dir: Option<PathBuf> = None;
    let mut contracts_path: Option<PathBuf> = None;
    let mut link_map_path: Option<PathBuf> = None;
    let mut report_path: Option<PathBuf> = None;
    let mut verbose = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--fragments-dir" => {
                i += 1;
                fragments_dir = Some(PathBuf::from(
                    args.get(i).ok_or("--fragments-dir requires a path")?,
                ));
            }
            "--contracts" => {
                i += 1;
                contracts_path = Some(PathBuf::from(
                    args.get(i).ok_or("--contracts requires a path")?,
                ));
            }
            "--link-map" => {
                i += 1;
                link_map_path = Some(PathBuf::from(
                    args.get(i).ok_or("--link-map requires a path")?,
                ));
            }
            "--report" => {
                i += 1;
                report_path = Some(PathBuf::from(
                    args.get(i).ok_or("--report requires a path")?,
                ));
            }
            "--verbose" | "-v" => {
                verbose = true;
            }
            other => {
                return Err(format!(
                    "unknown argument `{other}`\nusage: {LINK_AUDIT_USAGE}"
                ));
            }
        }
        i += 1;
    }

    let fragments_dir = fragments_dir
        .ok_or_else(|| format!("missing --fragments-dir\nusage: {LINK_AUDIT_USAGE}"))?;
    let store = BinaryFragmentStore::new(&fragments_dir, MAX_OBJECT_BYTES)?;
    let manifest_ids = store.list_manifests()?;
    if manifest_ids.is_empty() {
        return Err(format!(
            "no binary .qc unit manifests found under {}",
            fragments_dir.display()
        ));
    }

    let mut manifests = Vec::with_capacity(manifest_ids.len());
    for id in &manifest_ids {
        manifests.push(store.read_manifest(id)?);
    }

    let contracts = load_contracts(contracts_path.as_deref())?;
    let premise = load_link_premise(link_map_path.as_deref())?;
    if verbose {
        eprintln!(
            "[link-audit] loaded {} binary manifest(s) from {}",
            manifests.len(),
            fragments_dir.display()
        );
    }
    let report = link_audit(&store, &manifests, &contracts, &premise)?;
    if verbose {
        eprintln!(
            "[link-audit] audited {} function(s) across {} SCC(s) (peak_loaded_fragments={}, total_loads={}, relinked_components={}, relinked_functions={}, refuted={})",
            report.stats.function_count,
            report.stats.component_count,
            report.stats.peak_loaded_fragments,
            report.stats.total_fragment_loads,
            report.stats.relinked_components,
            report.stats.relinked_functions,
            report.refuted_contracts.len(),
        );
    }

    if let Some(path) = report_path {
        use std::io::{BufWriter, Write};
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let file = fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut writer = BufWriter::new(file);
        serde_json::to_writer_pretty(&mut writer, &report)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        writer
            .write_all(b"\n")
            .and_then(|()| writer.flush())
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }

    println!(
        "link-audit verdict={:?} units={} functions={} components={} peak_loaded_fragments={} relinked_functions={}",
        report.verdict,
        report.stats.unit_count,
        report.stats.function_count,
        report.stats.component_count,
        report.stats.peak_loaded_fragments,
        report.stats.relinked_functions,
    );
    Ok(report)
}

fn load_contracts(path: Option<&Path>) -> Result<ResourceContracts, String> {
    let Some(path) = path else {
        return Ok(ResourceContracts::default());
    };
    let manifest_text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    qcore_contract::contract_loader::load_resource_contract_manifest_text(base, &manifest_text)
        .map_err(|e| e.to_string())
}

fn load_link_premise(path: Option<&Path>) -> Result<ExternalLinkPremise, String> {
    let Some(path) = path else {
        return Ok(ExternalLinkPremise::default());
    };
    let map = crate::cross_unit_links::LinkMap::load(path)?;
    let mut homes = BTreeMap::new();
    for symbol in map.requested() {
        if let Some(home) = map.home_for(&symbol) {
            homes.insert(symbol, home.to_owned());
        }
    }
    Ok(ExternalLinkPremise {
        premise: map.premise,
        homes,
    })
}
