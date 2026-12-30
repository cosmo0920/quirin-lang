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

//! External `quirin-audit` subcommands (card **W45-AUDIT-SUBCOMMAND-PLUGINS**;
//! contract specification §C11.2): cargo-style plugins, run out of process,
//! whose verdict claims enter the result only through the checker-plugin
//! firewall.
//!
//! ```text
//! quirin-audit [--plugin-path DIR]... --output DIR [HOST-OPTIONS] NAME [ARGUMENTS...]
//! quirin-audit [--plugin-path DIR]... --list-plugins
//! ```
//!
//! * **Dispatch.** `NAME` is a subcommand name (`[a-z0-9][a-z0-9-]*`); a
//!   built-in name ([`BUILTINS`]) always wins and an external
//!   `quirin-audit-NAME` of that name is never run. A configuration path, the
//!   other first-argument form, contains a `.` or a `/`.
//! * **Search.** Only the declared path: every `--plugin-path DIR`, in order,
//!   then [`PLUGIN_PATH_VARIABLE`]. `PATH` is never searched. An unknown name
//!   is a usage error that lists the search path.
//! * **Arguments and environment.** The arguments after `NAME` pass verbatim.
//!   The environment is cleared except [`ENVIRONMENT_ALLOW_LIST`] and each
//!   `--plugin-env NAME`; the invocation record lists every name passed.
//! * **Protocol.** One [`Request`] (JSON) on standard input, one `Response`
//!   (JSON) on standard output, both [`PROTOCOL_VERSION`]
//!   (`quirin-audit-plugin`).
//! * **Quotas and confinement.** A wall-time quota and byte quotas on standard
//!   output and on standard error, which is captured to a file; a breach kills
//!   the plugin's process group (its own, created at spawn and captured by
//!   PID). The working directory is the declared output, and every artifact
//!   must resolve inside it with its declared SHA-256. This is containment of
//!   a process group and of the artifacts the host accepts, **not an OS
//!   sandbox** (standing constraint 26): nothing stops the plugin writing
//!   elsewhere, and a descendant that leaves the group escapes the kill.
//!   The wall-time quota counts analysis time: time during which the plugin
//!   keeps the [`SLOT_WAIT_MARKER`] in its output (all its work waits for a
//!   gate slot) is excluded, up to `--slot-wait-limit-ms` (default the overall
//!   wall bound; `0` counts every wait), and both are recorded (card
//!   MEASURE-QUOTA-AND-INCREMENTAL, requirement R7). A queue longer than the
//!   quota therefore does not kill a run that has hardly analysed
//!   (GATE-SLOT-FIFO-ORDER): a separate **overall wall bound**,
//!   `--wall-limit-ms` (default seven days, never below the quota), stops the
//!   run whatever it declares, with `plugin-wall-limit`. Both limits are sent
//!   to the plugin in its request's quotas and recorded in the run and
//!   invocation records.
//! * **Firewall.** Each claim is classified as a checker plugin's answer is
//!   ([`qcore_verifier_host::PluginClaim`]): the command line has no trusted
//!   checker for a subcommand plugin's certificate or witness, so an uncertified
//!   `Safe` or `Unsafe` is `Pending` (`plugin-claim-uncertified`), an `Unknown`
//!   is `Unknown`, and a spawn failure, timeout, quota breach, nonzero exit,
//!   malformed response, protocol-version mismatch, plugin-reported failure or
//!   artifact that does not verify is `Unknown`. A `CoreCertificate` has no
//!   public constructor, so no path here can make a claim `Safe`.
//! * **The join.** Every row of the result is the join (`Safe < Pending <
//!   Unknown < Unsafe`) of the host's verdict for that artifact (from
//!   `--audit-report`, else none), the run's verdict (`Unknown` for a failed
//!   run, else nothing) and the classified claims about it; the result's
//!   verdict is the join of every row and the run. A join never lowers a host
//!   verdict.
//!
//! Everything is recorded in `<report>` and `<report>.invocation.json`: the
//! plugin's path, SHA-256, protocol version and exit, the request, the
//! quotas, the verified artifacts and each claim with the plugin's identity.
//! The route writes no `.qo`; a `--qo` checkpoint is an input, verified whole
//! and passed by content digest.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
#[cfg(unix)]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
#[cfg(unix)]
use std::time::{Duration, Instant};

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate_for, legacy_certificate_expected_context,
};
use qcore_schemas::contract::{
    ContractTrust, ResourceContracts, ResourceFunctionContract, ResourceParameterMode,
    ResourceReturnMode, ResourceSummaryRecord,
};
use qcore_schemas::obligation::{
    Obligation, ObligationProperty, ObligationScope, ObligationSubject, TaskBounds,
    VerificationTask,
};
use qcore_schemas::plugin::{PluginId, TargetProfile, UnitIdentity, VerifierCapability};
use qcore_schemas::reason::ReasonCategory;
use qcore_schemas::sha256_hex;
use qcore_schemas::verdict::{PendingReason, ReasonedVerdict};
use qcore_verifier_host::{
    PluginClaim, PluginDiagnostic, SubcommandCertificateChecker, certify_subcommand_claim,
};

use crate::plugin_verdicts::{Answer, Contribution, Source, SourceKind, claim_kind, compose};
use quirin_audit_plugin::{
    AuditIdentity, DEFAULT_WALL_LIMIT_MS, ENVIRONMENT_ALLOW_LIST, EXECUTABLE_PREFIX, FileIdentity,
    Outcome, PLUGIN_PATH_VARIABLE, PROTOCOL_VERSION, ProposedVerdict, Quotas, Request, Response,
    VerdictClaim, VerifiedArtifact, parse_response, verify_artifacts,
};
// Read only by the unix wall-time accounting below; the doc links use it everywhere.
#[cfg_attr(not(unix), allow(unused_imports))]
use quirin_audit_plugin::SLOT_WAIT_MARKER;
use serde_json::{Value, json};

/// Usage text of the external-subcommand route.
pub const USAGE: &str = "usage: quirin-audit [--plugin-path DIR]... --output DIR [--report FILE] \
[--audit-report FILE] [--qo FILE]... [--load-path FILE] [--provider NAME]... [--timeout-ms N] \
[--slot-wait-limit-ms N] [--wall-limit-ms N] [--stdout-limit-bytes N] [--stderr-limit-bytes N] \
[--plugin-env NAME]... NAME [ARGUMENTS...]
       quirin-audit [--plugin-path DIR]... --list-plugins";

/// Every built-in subcommand of `quirin-audit` (`src/main.rs`). An external
/// executable of one of these names is never run.
pub const BUILTINS: [&str; 28] = [
    // Card CG19-ATOMIC-SOURCE-ROUTE (gateway rule 11i).
    "atomic-publication",
    "callback-task-handoff",
    "callback-task-handoff-fixture",
    "array-bounds",
    "checkpoint",
    "clear-cache",
    "compare",
    "contracts",
    "current",
    "cycle18-composition",
    "cycle18-obligations",
    "event-payload",
    "extract",
    "link-audit",
    "native-platform-matrix",
    "observed-wait",
    "parallel-races",
    "pinned",
    "pin",
    "pipeline",
    "plugin",
    "prepare",
    "repin",
    "timeout-teardown",
    "views",
    "wait-failures",
    "event-concurrency",
    "value-overflow",
];

/// The host options that take a value, all before `NAME`.
const VALUE_OPTIONS: [&str; 13] = [
    "--plugin-path",
    "--output",
    "--report",
    "--audit-report",
    "--qo",
    "--load-path",
    "--provider",
    "--timeout-ms",
    "--slot-wait-limit-ms",
    "--wall-limit-ms",
    "--stdout-limit-bytes",
    "--stderr-limit-bytes",
    "--plugin-env",
];

const LIST: &str = "--list-plugins";

/// What `quirin-audit-NAME` names: lowercase ASCII letters, digits and `-`,
/// not starting with `-`.
#[must_use]
pub fn is_subcommand_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Whether `name` is a built-in subcommand.
#[must_use]
pub fn is_builtin(name: &str) -> bool {
    BUILTINS.contains(&name)
}

/// Whether this route handles a command line whose first argument is
/// `first`: a host option, `--list-plugins`, or a subcommand name that is not
/// built in. `main` consults it after every built-in, before the
/// configuration-path form.
#[must_use]
pub fn claims(first: &str) -> bool {
    first == LIST
        || VALUE_OPTIONS.contains(&first)
        || (is_subcommand_name(first) && !is_builtin(first))
}

/// The parsed host options.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct HostOptions {
    pub plugin_paths: Vec<PathBuf>,
    pub list: bool,
    pub output: Option<PathBuf>,
    pub report: Option<PathBuf>,
    pub audit_report: Option<PathBuf>,
    pub checkpoints: Vec<PathBuf>,
    pub load_path: Option<PathBuf>,
    pub providers: Vec<String>,
    pub timeout_ms: Option<u64>,
    /// How much declared slot-wait time ([`SLOT_WAIT_MARKER`]) the wall-time
    /// quota excludes; `0` counts every wait (default: the overall wall bound).
    pub slot_wait_limit: Option<u64>,
    /// The overall wall bound on the run, analysis and declared waits together
    /// (default [`DEFAULT_WALL_LIMIT_MS`], or the quota if that is larger).
    pub wall_limit: Option<u64>,
    pub stdout_limit: Option<u64>,
    pub stderr_limit: Option<u64>,
    pub plugin_env: Vec<String>,
    pub name: Option<String>,
    pub arguments: Vec<String>,
}

/// Parse the host options, the name and the verbatim arguments.
///
/// # Errors
///
/// A usage error.
pub fn parse(arguments: &[String]) -> Result<HostOptions, String> {
    let mut options = HostOptions::default();
    let mut index = 0;
    while index < arguments.len() {
        let flag = arguments[index].as_str();
        if flag == LIST {
            options.list = true;
            index += 1;
            continue;
        }
        if !flag.starts_with("--") {
            options.name = Some(flag.to_owned());
            options.arguments = arguments[index + 1..].to_vec();
            break;
        }
        if !VALUE_OPTIONS.contains(&flag) {
            return Err(format!("unknown host option `{flag}`"));
        }
        let value = arguments
            .get(index + 1)
            .ok_or_else(|| format!("{flag} requires a value"))?
            .clone();
        let once = |slot: &mut Option<PathBuf>| {
            if slot.replace(PathBuf::from(&value)).is_some() {
                return Err(format!("{flag} is given twice"));
            }
            Ok(())
        };
        let number = |slot: &mut Option<u64>| {
            let parsed = value
                .parse::<u64>()
                .ok()
                .filter(|parsed| *parsed > 0)
                .ok_or_else(|| format!("{flag} requires a positive integer"))?;
            if slot.replace(parsed).is_some() {
                return Err(format!("{flag} is given twice"));
            }
            Ok(())
        };
        match flag {
            "--plugin-path" => options.plugin_paths.push(PathBuf::from(&value)),
            "--output" => once(&mut options.output)?,
            "--report" => once(&mut options.report)?,
            "--audit-report" => once(&mut options.audit_report)?,
            "--load-path" => once(&mut options.load_path)?,
            "--qo" => options.checkpoints.push(PathBuf::from(&value)),
            "--provider" => options.providers.push(value.clone()),
            "--timeout-ms" => number(&mut options.timeout_ms)?,
            "--wall-limit-ms" => number(&mut options.wall_limit)?,
            "--slot-wait-limit-ms" => {
                let parsed = value
                    .parse::<u64>()
                    .map_err(|_| format!("{flag} requires a non-negative integer"))?;
                if options.slot_wait_limit.replace(parsed).is_some() {
                    return Err(format!("{flag} is given twice"));
                }
            }
            "--stdout-limit-bytes" => number(&mut options.stdout_limit)?,
            "--stderr-limit-bytes" => number(&mut options.stderr_limit)?,
            "--plugin-env" => options.plugin_env.push(value.clone()),
            _ => unreachable!("every value option is matched"),
        }
        index += 2;
    }
    if options.list && options.name.is_some() {
        return Err("--list-plugins takes no subcommand".into());
    }
    if !options.list && options.name.is_none() {
        return Err("no subcommand name".into());
    }
    Ok(options)
}

/// The declared search path: every `--plugin-path`, then the variable's
/// entries. Relative directories are taken against `cwd`.
#[must_use]
pub fn search_path(flags: &[PathBuf], variable: Option<OsString>, cwd: &Path) -> Vec<PathBuf> {
    let mut directories: Vec<PathBuf> = flags.iter().map(|path| cwd.join(path)).collect();
    if let Some(variable) = variable {
        directories.extend(
            std::env::split_paths(&variable)
                .filter(|path| !path.as_os_str().is_empty())
                .map(|path| cwd.join(path)),
        );
    }
    directories
}

fn executable_name(name: &str) -> String {
    format!("{EXECUTABLE_PREFIX}{name}{}", std::env::consts::EXE_SUFFIX)
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// The first `quirin-audit-NAME` on the search path, or none. A built-in name
/// is never looked up.
#[must_use]
pub fn find(name: &str, directories: &[PathBuf]) -> Option<PathBuf> {
    if is_builtin(name) || !is_subcommand_name(name) {
        return None;
    }
    directories
        .iter()
        .map(|directory| directory.join(executable_name(name)))
        .find(|candidate| is_executable(candidate))
}

/// Every `quirin-audit-*` executable on the search path, in search order:
/// (name, path, how it is reached).
#[must_use]
pub fn list(directories: &[PathBuf]) -> Vec<(String, PathBuf, &'static str)> {
    let mut found = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for directory in directories {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        let mut names: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let file = entry.file_name().into_string().ok()?;
                let stem = file.strip_suffix(std::env::consts::EXE_SUFFIX)?;
                let name = stem.strip_prefix(EXECUTABLE_PREFIX)?;
                (is_subcommand_name(name) && is_executable(&entry.path()))
                    .then(|| (name.to_owned(), entry.path()))
            })
            .collect();
        names.sort();
        for (name, path) in names {
            let how = if is_builtin(&name) {
                "shadowed by a built-in; never run"
            } else if !seen.insert(name.clone()) {
                "shadowed by an earlier directory"
            } else {
                "runs"
            };
            found.push((name, path, how));
        }
    }
    found
}

/// Entry point of the external-subcommand route. Exit 0: the plugin completed
/// and the report is written; 1: the run failed (the report is written, its
/// verdict `Unknown`); 2: a usage error or a refused input, nothing run.
pub fn main(arguments: Vec<String>) -> ExitCode {
    let usage = |error: String| {
        eprintln!("quirin-audit: {error}\n{USAGE}");
        ExitCode::from(2)
    };
    let options = match parse(&arguments) {
        Ok(options) => options,
        Err(error) => return usage(error),
    };
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(error) => return usage(error.to_string()),
    };
    let directories = search_path(
        &options.plugin_paths,
        std::env::var_os(PLUGIN_PATH_VARIABLE),
        &cwd,
    );
    if options.list {
        println!("plugin search path (--plugin-path, then {PLUGIN_PATH_VARIABLE}; never PATH):");
        for directory in &directories {
            println!("  {}", directory.display());
        }
        for (name, path, how) in list(&directories) {
            println!("{name}\t{}\t{how}", path.display());
        }
        return ExitCode::SUCCESS;
    }
    let name = options.name.clone().expect("parse requires a name");
    if is_builtin(&name) {
        return usage(format!(
            "`{name}` is a built-in subcommand: host options precede only external subcommands, \
             and an external `{}` is never run",
            executable_name(&name)
        ));
    }
    if !is_subcommand_name(&name) {
        return usage(format!("`{name}` is not a subcommand name"));
    }
    let Some(executable) = find(&name, &directories) else {
        return usage(format!(
            "no subcommand `{name}`: it is not built in, and no executable `{}` is on the plugin \
             search path [{}] (--plugin-path DIR, then {PLUGIN_PATH_VARIABLE}; PATH is not \
             searched)",
            executable_name(&name),
            directories
                .iter()
                .map(|directory| directory.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    };
    let prepared = match prepare(&options, &name, &executable, &cwd) {
        Ok(prepared) => prepared,
        Err(error) => return usage(error),
    };
    match execute(&prepared, &arguments, &directories) {
        Ok(completed) => {
            if completed {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("quirin-audit: the subcommand record could not be written: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Everything decided before the plugin runs.
#[derive(Debug)]
pub struct Prepared {
    pub name: String,
    pub executable: PathBuf,
    pub executable_sha256: String,
    pub request: Request,
    pub report: PathBuf,
    pub stderr_log: PathBuf,
    pub environment: Vec<(String, OsString)>,
    pub host: BTreeMap<String, ReasonedVerdict>,
    /// Provenance trust verification of `--audit-report` (`W45-SUBCOMMAND-HOST-REPORT-TRUST`).
    pub host_report_trust: Option<HostReportTrust>,
    /// Verdict tuple, unit coverage, and scope compatibility of `--audit-report`
    /// (`SUBCOMMAND-HOST-REPORT-SCOPE`).
    pub host_report_scope: Option<HostReportScope>,
    /// Parsed `--audit-report` JSON for function/unit row composition
    /// (`SUBCOMMAND-CLAIMS-INTO-AUDIT-ROWS`).
    pub host_report_document: Option<Value>,
    /// The most declared slot-wait time the wall-time quota excludes.
    pub slot_wait_limit_ms: u64,
    /// The overall wall bound: the run is stopped when it has lasted this
    /// long, analysis and declared waits together.
    pub wall_limit_ms: u64,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn identity_of(path: &Path) -> Result<FileIdentity, String> {
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(FileIdentity {
        sha256: sha256_hex(&read(&canonical)?),
        path: canonical.display().to_string(),
    })
}

/// A report path's canonical spelling (its parent created and resolved).
fn settle(path: &Path) -> Result<PathBuf, String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let name = path
        .file_name()
        .ok_or_else(|| format!("{} names no file", path.display()))?;
    let parent = match parent {
        Some(parent) => {
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
            parent
                .canonicalize()
                .map_err(|error| format!("{}: {error}", parent.display()))?
        }
        None => std::env::current_dir().map_err(|error| error.to_string())?,
    };
    Ok(parent.join(name))
}

/// Check every input and build the request. Nothing runs yet.
///
/// # Errors
///
/// A missing `--output`, an unreadable or invalid input, a provider without
/// a load path or not on it, or checkpoints of different runs.
pub fn prepare(
    options: &HostOptions,
    name: &str,
    executable: &Path,
    cwd: &Path,
) -> Result<Prepared, String> {
    let defaults = Quotas::default();
    let quota_ms = options.timeout_ms.unwrap_or(defaults.wall_time_ms);
    let wall_limit_ms = match options.wall_limit {
        Some(limit) if limit < quota_ms => {
            return Err(format!(
                "--wall-limit-ms {limit} is below the wall-time quota of {quota_ms} ms \
                 (--timeout-ms): the overall bound cannot be shorter than the analysis it bounds"
            ));
        }
        Some(limit) => limit,
        None => DEFAULT_WALL_LIMIT_MS.max(quota_ms),
    };
    let slot_wait_limit_ms = options.slot_wait_limit.unwrap_or(wall_limit_ms);
    let output = options
        .output
        .as_ref()
        .ok_or("an external subcommand requires --output DIR (its working directory and the only place its artifacts may lie)")?;
    let output = cwd.join(output);
    fs::create_dir_all(&output).map_err(|error| format!("{}: {error}", output.display()))?;
    let output = output
        .canonicalize()
        .map_err(|error| format!("{}: {error}", output.display()))?;
    let report = settle(&options.report.as_ref().map_or_else(
        || output.join(format!("{EXECUTABLE_PREFIX}{name}.report.json")),
        |report| cwd.join(report),
    ))?;
    let stderr_log = report.with_extension("stderr.log");

    let load_path = match &options.load_path {
        None => {
            if !options.providers.is_empty() {
                return Err(
                    "--provider selects crates on a load path; pass --load-path FILE".into(),
                );
            }
            None
        }
        Some(path) => {
            let path = cwd.join(path);
            let manifest =
                qcore_contract::load_path_manifest::load_contract_load_path_manifest(&path)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
            for provider in &options.providers {
                if manifest.load_path.crate_named(provider).is_none() {
                    return Err(format!(
                        "provider `{provider}` is not on the load path {}",
                        path.display()
                    ));
                }
            }
            Some(identity_of(&path)?)
        }
    };

    let mut identity = AuditIdentity::default();
    let mut checkpoints = Vec::new();
    let mut verified_checkpoints: Vec<VerifiedCheckpointRows> = Vec::new();
    for path in &options.checkpoints {
        let path = cwd.join(path);
        let mut reader = crate::checkpoint::CheckpointReader::open(&path)?;
        reader.verify()?;
        let section: crate::checkpoint::IdentitySection = reader.section("identity")?;
        let contracts = serde_json::to_value(&section.run.contracts)
            .map_err(|error| error.to_string())
            .and_then(|value| crate::checkpoint::json_sha256(&value))?;
        let this = AuditIdentity {
            revision: Some(section.run.source_revision.clone()),
            contract_set_sha256: Some(contracts),
            refuted_table_sha256: Some(section.run.contracts.refuted_table_sha256.clone()),
        };
        if checkpoints.is_empty() {
            identity = this;
        } else if identity != this {
            return Err(format!(
                "{} belongs to another run (revision, contract set or refutation table differs)",
                path.display()
            ));
        }
        let sha256 = reader.content_sha256()?;
        verified_checkpoints.push(VerifiedCheckpointRows {
            sha256: sha256.clone(),
            rows: checkpoint_unit_rows(&mut reader)
                .map_err(|error| format!("{}: {error}", path.display()))?,
        });
        checkpoints.push(FileIdentity {
            path: path
                .canonicalize()
                .map_err(|error| error.to_string())?
                .display()
                .to_string(),
            sha256,
        });
    }

    let (host, audit_report, host_report_trust, host_report_scope, host_report_document) =
        match &options.audit_report {
            None => (BTreeMap::new(), None, None, None, None),
            Some(path) => {
                let path = cwd.join(path);
                let canonical = path
                    .canonicalize()
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                let bytes = read(&canonical)?;
                let file_identity = FileIdentity {
                    sha256: sha256_hex(&bytes),
                    path: canonical.display().to_string(),
                };
                let document: Value = serde_json::from_slice(&bytes)
                    .map_err(|error| format!("{}: {error}", canonical.display()))?;
                let parsed_host = host_verdicts(&document)
                    .map_err(|error| format!("{}: {error}", canonical.display()))?;
                let trust =
                    verify_host_report_trust(&canonical, &bytes, &document, &verified_checkpoints);
                let scope = extract_host_report_scope(
                    &canonical,
                    &document,
                    &verified_checkpoints,
                    &identity,
                );
                let host = apply_host_report_trust(parsed_host, &trust);
                let host = apply_host_report_scope_to_host(host, &scope);
                (
                    host,
                    Some(file_identity),
                    Some(trust),
                    Some(scope),
                    Some(document),
                )
            }
        };

    let executable = executable
        .canonicalize()
        .map_err(|error| format!("{}: {error}", executable.display()))?;
    let executable_sha256 = sha256_hex(&read(&executable)?);

    let mut environment = Vec::new();
    for variable in ENVIRONMENT_ALLOW_LIST
        .iter()
        .map(|name| (*name).to_owned())
        .chain(options.plugin_env.iter().cloned())
    {
        if environment.iter().any(|(name, _)| *name == variable) {
            continue;
        }
        if let Some(value) = std::env::var_os(&variable) {
            environment.push((variable, value));
        }
    }

    let request = Request {
        load_path,
        providers: options.providers.clone(),
        identity,
        audit_report,
        checkpoints,
        quotas: Quotas {
            wall_time_ms: quota_ms,
            stdout_bytes: options.stdout_limit.unwrap_or(defaults.stdout_bytes),
            stderr_bytes: options.stderr_limit.unwrap_or(defaults.stderr_bytes),
            slot_wait_limit_ms: Some(slot_wait_limit_ms),
            wall_limit_ms: Some(wall_limit_ms),
        },
        report: report.display().to_string(),
        ..Request::new(name, options.arguments.clone(), cwd, &output)
    };
    Ok(Prepared {
        name: name.to_owned(),
        executable,
        executable_sha256,
        request,
        report,
        stderr_log,
        environment,
        host,
        host_report_trust,
        host_report_scope,
        host_report_document,
        slot_wait_limit_ms,
        wall_limit_ms,
    })
}

/// The host's verdicts from an audit report: each unit row's `status` by its
/// `file` (a `data_only` row carries none; a `gateway_failure` is `Unknown`).
///
/// # Errors
///
/// A report without `units`, a row without `file` or `status`, or a status
/// outside the vocabulary.
pub fn host_verdicts(report: &Value) -> Result<BTreeMap<String, ReasonedVerdict>, String> {
    let units = report["units"]
        .as_array()
        .ok_or("the audit report has no `units` array")?;
    let mut host = BTreeMap::<String, ReasonedVerdict>::new();
    for unit in units {
        let file = unit["file"].as_str().ok_or("a unit row has no `file`")?;
        let status = unit["status"]
            .as_str()
            .ok_or("a unit row has no `status`")?;
        let reason = unit["reason"].as_str().unwrap_or("").to_owned();
        let category = unit["reason_code"]
            .as_str()
            .and_then(|code| code.parse::<ReasonCategory>().ok());
        let detail = |fallback: &str| {
            if reason.is_empty() {
                format!("audit report: {file} is {fallback}")
            } else {
                format!("audit report: {reason}")
            }
        };
        let unknown = |category: ReasonCategory, detail: String| {
            ReasonedVerdict::unknown(category, detail)
                .expect("a category that is not human-resolvable")
        };
        let verdict = match status {
            "Safe" => ReasonedVerdict::safe(),
            "Unsafe" => ReasonedVerdict::violation(
                unit["reason_code"].as_str().unwrap_or("audit-report"),
                detail("provisional Unsafe"),
            ),
            "Pending" => match category.and_then(PendingReason::from_category) {
                Some(pending) => ReasonedVerdict::pending(pending, detail("Pending")),
                None => unknown(
                    ReasonCategory::MissingPremise,
                    format!(
                        "audit report: {file} is Pending without a human-resolvable reason code"
                    ),
                ),
            },
            "Unknown" => unknown(
                category
                    .filter(|category| !category.is_human_resolvable())
                    .unwrap_or(ReasonCategory::IncompleteObligationCoverage),
                detail("Unknown"),
            ),
            "gateway_failure" => unknown(
                ReasonCategory::IncompleteObligationCoverage,
                detail("a gateway failure"),
            ),
            "data_only" => continue,
            other => return Err(format!("unit {file}: status `{other}` is not a verdict")),
        };
        let joined = match host.remove(file) {
            Some(existing) => existing.join(verdict),
            None => verdict,
        };
        host.insert(file.to_owned(), joined);
    }
    Ok(host)
}

/// Provenance trust verdict for an `--audit-report` input
/// (`W45-SUBCOMMAND-HOST-REPORT-TRUST`, card FQ-63).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum HostReportTrust {
    /// Bound by the sibling `<report>.invocation.json` that `quirin-audit`
    /// wrote with the report: its `report_sha256` is the report's SHA-256.
    BoundByInvocation { invocation_sha256: String },
    /// Bound by verified `.qo` checkpoints: every unit row of the report is,
    /// member for member, a row one of them records.
    BoundByCheckpoint { checkpoints_sha256: Vec<String> },
    /// No verified provenance record binds this report.
    Unbound { reason: String },
    /// A provenance record exists, but its digest or rows disagree with the report.
    Tampered { reason: String },
}

impl HostReportTrust {
    /// Whether the report is bound to a verified audit identity.
    #[must_use]
    pub fn is_bound(&self) -> bool {
        matches!(
            self,
            Self::BoundByInvocation { .. } | Self::BoundByCheckpoint { .. }
        )
    }
}

/// What the sibling `<report>.invocation.json` says about the report's bytes
/// (`QCore.SubcommandCertificateRoute.InvocationEvidence`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvocationEvidence {
    /// No sibling invocation record.
    Absent,
    /// A sibling record that cannot be read or is not a JSON object.
    Unusable,
    /// A record without a `report_sha256` string (one written before card FQ-63).
    NoDigest,
    /// Its `report_sha256` is the report's SHA-256.
    DigestMatches,
    /// Its `report_sha256` is another digest.
    DigestDiffers,
}

/// What the verified `--qo` checkpoints say about the report's unit rows
/// (`QCore.SubcommandCertificateRoute.CheckpointEvidence`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckpointEvidence {
    /// No `--qo` checkpoint was given.
    NoCheckpoints,
    /// Every unit row of the report equals a row a checkpoint records.
    AllRowsRecorded,
    /// Some row's file is in no checkpoint (and none is contradicted).
    SomeRowUnrecorded,
    /// Some row's file is recorded, but by no equal row.
    SomeRowContradicted,
}

/// The four trust classes, without their recorded reasons
/// (`QCore.SubcommandCertificateRoute.HostTrust`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostTrustClass {
    BoundByInvocation,
    BoundByCheckpoint,
    Unbound,
    Tampered,
}

/// The trust decision (`QCore.SubcommandCertificateRoute.classifyHostTrust`,
/// bound to it by `tests/vectors/subcommand_host_report_trust.vectors.json`):
/// any contradicting record makes the report tampered; otherwise a matching
/// invocation digest, or checkpoints recording every row, binds it; anything
/// else is unbound.
#[must_use]
pub fn classify_host_report_trust(
    invocation: InvocationEvidence,
    checkpoints: CheckpointEvidence,
) -> HostTrustClass {
    use CheckpointEvidence as C;
    use InvocationEvidence as I;
    match (invocation, checkpoints) {
        (I::Unusable | I::DigestDiffers, _) | (_, C::SomeRowContradicted) => {
            HostTrustClass::Tampered
        }
        (I::DigestMatches, _) => HostTrustClass::BoundByInvocation,
        (_, C::AllRowsRecorded) => HostTrustClass::BoundByCheckpoint,
        _ => HostTrustClass::Unbound,
    }
}

/// A verified `--qo` checkpoint's content digest and its unit rows.
#[derive(Clone, Debug, PartialEq)]
pub struct VerifiedCheckpointRows {
    pub sha256: String,
    pub rows: Vec<Value>,
}

/// A checkpoint's unit rows, each the union of its preparation, lowering and
/// verdict members: the rows composition writes into the report
/// (`crate::compose`).
///
/// # Errors
///
/// A section that does not decode, step sections that disagree on the unit
/// count, or a row that repeats a member.
pub fn checkpoint_unit_rows(
    reader: &mut crate::checkpoint::CheckpointReader,
) -> Result<Vec<Value>, String> {
    use crate::checkpoint::RowStepSection;
    let preparation = reader.section::<RowStepSection>("preparation")?;
    let lowering = reader.section::<RowStepSection>("lowering")?;
    let verdicts = reader.section::<RowStepSection>("verdicts")?;
    if preparation.units.len() != lowering.units.len()
        || preparation.units.len() != verdicts.units.len()
    {
        return Err("step sections disagree on the unit count".into());
    }
    let mut rows = Vec::with_capacity(verdicts.units.len());
    for ((preparation, lowering), verdicts) in preparation
        .units
        .iter()
        .zip(&lowering.units)
        .zip(&verdicts.units)
    {
        let mut row = serde_json::Map::new();
        for member in preparation
            .members
            .iter()
            .chain(&lowering.members)
            .chain(&verdicts.members)
        {
            if row
                .insert(member.key.clone(), member.value.to_json()?)
                .is_some()
            {
                return Err(format!("a unit row repeats member `{}`", member.key));
            }
        }
        rows.push(Value::Object(row));
    }
    Ok(rows)
}

/// Compare the report's unit rows with the verified checkpoints' rows: a row
/// is recorded when a checkpoint holds an equal row, contradicted when
/// checkpoints record its file only by other rows, and unrecorded otherwise.
/// The reason names the first contradicted (else unrecorded) row.
#[must_use]
pub fn checkpoint_row_evidence(
    report: &Value,
    checkpoints: &[VerifiedCheckpointRows],
) -> (CheckpointEvidence, Option<String>) {
    if checkpoints.is_empty() {
        return (CheckpointEvidence::NoCheckpoints, None);
    }
    let Some(units) = report["units"].as_array() else {
        return (
            CheckpointEvidence::SomeRowUnrecorded,
            Some("the report has no `units` array".into()),
        );
    };
    let mut unrecorded = None;
    for unit in units {
        let file = unit["file"].as_str();
        let mut same_file = checkpoints
            .iter()
            .flat_map(|checkpoint| &checkpoint.rows)
            .filter(|row| file.is_some() && row["file"].as_str() == file)
            .peekable();
        if same_file.peek().is_none() {
            unrecorded.get_or_insert_with(|| {
                format!(
                    "unit row `{}` is recorded by no `--qo` checkpoint",
                    file.unwrap_or("<no file>")
                )
            });
            continue;
        }
        if !same_file.any(|row| row == unit) {
            return (
                CheckpointEvidence::SomeRowContradicted,
                Some(format!(
                    "unit row `{}` differs from every row the `--qo` checkpoints record for it",
                    file.unwrap_or("<no file>")
                )),
            );
        }
    }
    match unrecorded {
        Some(reason) => (CheckpointEvidence::SomeRowUnrecorded, Some(reason)),
        None => (CheckpointEvidence::AllRowsRecorded, None),
    }
}

/// Verify that `--audit-report` is bound to a verified audit identity: the
/// `report_sha256` of the sibling `<report>.invocation.json` `quirin-audit`
/// wrote with it, or verified `.qo` checkpoints recording every unit row.
/// Unbound or tampered reports fail closed ([`classify_host_report_trust`]).
///
/// The invocation record and a `.qo` file are integrity records, not
/// signatures: they bind the report to what the audit wrote, and a report
/// edited without them is refused, but whoever rewrites the record with the
/// report is not detected (follow-up `HOST-REPORT-AUTHENTICATION`).
#[must_use]
pub fn verify_host_report_trust(
    report_path: &Path,
    report_bytes: &[u8],
    document: &Value,
    verified_checkpoints: &[VerifiedCheckpointRows],
) -> HostReportTrust {
    let actual_sha256 = sha256_hex(report_bytes);
    let invocation_path = report_path.with_extension("invocation.json");
    let invocation_bytes = invocation_path.exists().then(|| fs::read(&invocation_path));
    let (invocation, invocation_reason) = match &invocation_bytes {
        None => (
            InvocationEvidence::Absent,
            format!("no sibling invocation record {}", invocation_path.display()),
        ),
        Some(Err(error)) => (
            InvocationEvidence::Unusable,
            format!(
                "unreadable sibling invocation record {}: {error}",
                invocation_path.display()
            ),
        ),
        Some(Ok(bytes)) => match serde_json::from_slice::<Value>(bytes) {
            Ok(record) if record.is_object() => match record["report_sha256"].as_str() {
                Some(recorded) if recorded == actual_sha256 => {
                    (InvocationEvidence::DigestMatches, String::new())
                }
                Some(recorded) => (
                    InvocationEvidence::DigestDiffers,
                    format!(
                        "report SHA-256 {actual_sha256} does not match the `report_sha256` {recorded} of sibling invocation record {}",
                        invocation_path.display()
                    ),
                ),
                None => (
                    InvocationEvidence::NoDigest,
                    format!(
                        "sibling invocation record {} carries no `report_sha256` binding",
                        invocation_path.display()
                    ),
                ),
            },
            _ => (
                InvocationEvidence::Unusable,
                format!(
                    "malformed sibling invocation record {}",
                    invocation_path.display()
                ),
            ),
        },
    };
    let (checkpoint, checkpoint_reason) = checkpoint_row_evidence(document, verified_checkpoints);
    let checkpoint_reason =
        checkpoint_reason.unwrap_or_else(|| "no `--qo` checkpoint was given".into());
    match classify_host_report_trust(invocation, checkpoint) {
        HostTrustClass::BoundByInvocation => HostReportTrust::BoundByInvocation {
            invocation_sha256: invocation_bytes
                .and_then(Result::ok)
                .map_or_else(String::new, |bytes| sha256_hex(&bytes)),
        },
        HostTrustClass::BoundByCheckpoint => HostReportTrust::BoundByCheckpoint {
            checkpoints_sha256: verified_checkpoints
                .iter()
                .map(|checkpoint| checkpoint.sha256.clone())
                .collect(),
        },
        HostTrustClass::Tampered => HostReportTrust::Tampered {
            reason: if matches!(
                invocation,
                InvocationEvidence::Unusable | InvocationEvidence::DigestDiffers
            ) {
                invocation_reason
            } else {
                checkpoint_reason
            },
        },
        HostTrustClass::Unbound => HostReportTrust::Unbound {
            reason: format!(
                "no verified audit identity binds this `--audit-report`: {invocation_reason}; {checkpoint_reason}"
            ),
        },
    }
}

/// Apply [`HostReportTrust`] to parsed host verdicts: a bound report keeps its
/// verdicts; an unbound or tampered report joins every host row with `Unknown`
/// (`host-report-unbound` / `host-report-tampered`) so no forged `Safe` can stand.
#[must_use]
pub fn apply_host_report_trust(
    host: BTreeMap<String, ReasonedVerdict>,
    trust: &HostReportTrust,
) -> BTreeMap<String, ReasonedVerdict> {
    let downgrade = match trust {
        HostReportTrust::BoundByInvocation { .. } | HostReportTrust::BoundByCheckpoint { .. } => {
            return host;
        }
        HostReportTrust::Unbound { reason } => ReasonedVerdict::unknown(
            ReasonCategory::ProviderFailure,
            format!("host-report-unbound: {reason}"),
        )
        .expect("provider failure is an analyser category"),
        HostReportTrust::Tampered { reason } => ReasonedVerdict::unknown(
            ReasonCategory::ProviderFailure,
            format!("host-report-tampered: {reason}"),
        )
        .expect("provider failure is an analyser category"),
    };
    host.into_iter()
        .map(|(file, verdict)| (file, verdict.join(downgrade.clone())))
        .collect()
}

/// The host report's verdict-contract tuple (AGENTS.md invariant 2; card
/// `SUBCOMMAND-HOST-REPORT-SCOPE`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HostVerdictTuple {
    pub property: String,
    pub semantic_profile: String,
    pub scope: String,
    pub bounds: String,
    pub assumptions: BTreeSet<String>,
    pub evidence_version: String,
}

/// Classification of how much of the audited unit universe a host report covers
/// (`SUBCOMMAND-HOST-REPORT-SCOPE`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostCoverageKind {
    /// Whole-universe report: no subset selection and no checkpoint units omitted.
    Whole,
    /// Partial/subset report whose partial scope is explicitly named.
    PartialNamed { scope_name: String },
    /// Partial/subset report without a named partial scope (fails closed on aggregate).
    PartialUnnamed { reason: String },
}

/// Unit coverage summary extracted from `--audit-report`, its sibling records,
/// and any verified `--qo` checkpoints (`SUBCOMMAND-HOST-REPORT-SCOPE`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct HostUnitCoverage {
    pub reported_units: usize,
    pub total_units: Option<usize>,
    pub reported_files: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing_checkpoint_files: Vec<String>,
    #[serde(flatten)]
    pub coverage: HostCoverageKind,
}

/// Abstract coverage evidence (`QCore.SubcommandHostReportScope.CoverageEvidence`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverageEvidence {
    Whole,
    PartialNamed,
    PartialUnnamed,
}

/// Abstract scope compatibility (`QCore.SubcommandHostReportScope.ScopeCompatibility`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeCompatibility {
    Compatible,
    Mismatched,
}

/// Pure scope classification (`QCore.SubcommandHostReportScope.HostScopeClass`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostScopeClass {
    WholeCompatible,
    PartialScoped,
    FailClosedUnknown,
}

/// Pure scope decision (`QCore.SubcommandHostReportScope.classifyHostScope`,
/// bound to it by `tests/vectors/subcommand_host_report_scope.vectors.json`):
/// any scope mismatch or unnamed partial coverage fails closed to
/// [`HostScopeClass::FailClosedUnknown`]; named partial coverage yields
/// [`HostScopeClass::PartialScoped`]; whole compatible coverage yields
/// [`HostScopeClass::WholeCompatible`].
#[must_use]
pub fn classify_host_report_scope(
    coverage: CoverageEvidence,
    compatibility: ScopeCompatibility,
) -> HostScopeClass {
    match (compatibility, coverage) {
        (ScopeCompatibility::Mismatched, _)
        | (ScopeCompatibility::Compatible, CoverageEvidence::PartialUnnamed) => {
            HostScopeClass::FailClosedUnknown
        }
        (ScopeCompatibility::Compatible, CoverageEvidence::Whole) => {
            HostScopeClass::WholeCompatible
        }
        (ScopeCompatibility::Compatible, CoverageEvidence::PartialNamed) => {
            HostScopeClass::PartialScoped
        }
    }
}

/// Preserved verdict tuple, unit coverage, and scope compatibility of a bound
/// `--audit-report` (`SUBCOMMAND-HOST-REPORT-SCOPE`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct HostReportScope {
    pub status: &'static str,
    pub verdict_tuple: HostVerdictTuple,
    pub unit_coverage: HostUnitCoverage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mismatch_reason: Option<String>,
    /// Explicit `semantic_profile` / `profile` declared by the host report or
    /// its sibling invocation record, used to check subcommand claim compatibility.
    #[serde(skip)]
    pub explicit_semantic_profile: Option<String>,
}

impl HostReportScope {
    #[must_use]
    pub fn coverage_evidence(&self) -> CoverageEvidence {
        match &self.unit_coverage.coverage {
            HostCoverageKind::Whole => CoverageEvidence::Whole,
            HostCoverageKind::PartialNamed { .. } => CoverageEvidence::PartialNamed,
            HostCoverageKind::PartialUnnamed { .. } => CoverageEvidence::PartialUnnamed,
        }
    }

    #[must_use]
    pub fn compatibility(&self) -> ScopeCompatibility {
        if self.mismatch_reason.is_some() {
            ScopeCompatibility::Mismatched
        } else {
            ScopeCompatibility::Compatible
        }
    }

    #[must_use]
    pub fn scope_class(&self) -> HostScopeClass {
        classify_host_report_scope(self.coverage_evidence(), self.compatibility())
    }

    /// Aggregate scope descriptor recorded on the subcommand report and
    /// invocation record so a partial aggregate always names its scope (or
    /// records why it failed closed to `Unknown`).
    #[must_use]
    pub fn aggregate_scope_json(&self) -> Value {
        if let Some(reason) = &self.mismatch_reason {
            return json!({
                "kind": "mismatch",
                "reported_units": self.unit_coverage.reported_units,
                "total_units": self.unit_coverage.total_units,
                "reason": reason,
            });
        }
        match &self.unit_coverage.coverage {
            HostCoverageKind::Whole => json!({
                "kind": "whole",
                "reported_units": self.unit_coverage.reported_units,
                "total_units": self.unit_coverage.total_units,
            }),
            HostCoverageKind::PartialNamed { scope_name } => json!({
                "kind": "partial",
                "scope_name": scope_name,
                "reported_units": self.unit_coverage.reported_units,
                "total_units": self.unit_coverage.total_units,
            }),
            HostCoverageKind::PartialUnnamed { reason } => json!({
                "kind": "partial_unnamed",
                "reported_units": self.unit_coverage.reported_units,
                "total_units": self.unit_coverage.total_units,
                "reason": reason,
            }),
        }
    }

    /// Per-row host coverage summary attached beside `verdict_tuple` on joined rows.
    #[must_use]
    pub fn row_coverage_json(&self) -> Value {
        json!({
            "status": self.status,
            "reported_units": self.unit_coverage.reported_units,
            "total_units": self.unit_coverage.total_units,
            "coverage": self.unit_coverage.coverage,
        })
    }
}

fn non_empty_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn read_json_object(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value.is_object().then_some(value)
}

fn is_subset_selection_object(selection: &Value) -> bool {
    let Some(obj) = selection.as_object() else {
        return false;
    };
    obj.contains_key("groups")
        || obj.contains_key("name")
        || obj.contains_key("scope_name")
        || obj.get("partial").and_then(Value::as_bool) == Some(true)
}

fn collect_selection_files(selection: &Value) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    for group in selection["groups"].as_array().into_iter().flatten() {
        for file in group["files"].as_array().into_iter().flatten() {
            if let Some(file) = file.as_str().filter(|s| !s.is_empty()) {
                files.insert(file.to_owned());
            }
        }
    }
    files
}

/// Extract the host report's verdict tuple, unit coverage, and scope
/// compatibility from `--audit-report`, its sibling records
/// (`.invocation.json`, `.components.json`, `.contracts.json`,
/// `.assumptions.json`), and verified `--qo` checkpoints
/// (`SUBCOMMAND-HOST-REPORT-SCOPE`).
#[must_use]
pub fn extract_host_report_scope(
    report_path: &Path,
    document: &Value,
    verified_checkpoints: &[VerifiedCheckpointRows],
    checkpoint_identity: &AuditIdentity,
) -> HostReportScope {
    let invocation = read_json_object(&report_path.with_extension("invocation.json"));
    let components_sidecar: Option<qcore_schemas::composition::ComponentSidecar> =
        fs::read(crate::report_components::sidecar_path(report_path))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let contracts_sidecar = read_json_object(&report_path.with_extension("contracts.json"));
    let assumptions_sidecar = read_json_object(&report_path.with_extension("assumptions.json"));

    let first_component = components_sidecar
        .as_ref()
        .and_then(|sidecar| sidecar.contribution.components().next());

    let mut reported_files_set = BTreeSet::new();
    let mut libraries = BTreeSet::new();
    for unit in document["units"].as_array().into_iter().flatten() {
        if unit["status"].as_str() == Some("data_only") {
            continue;
        }
        if let Some(file) = non_empty_str(unit.get("file")) {
            reported_files_set.insert(file);
        }
        if let Some(library) = non_empty_str(unit.get("library")) {
            libraries.insert(library);
        }
    }
    let reported_files: Vec<String> = reported_files_set.iter().cloned().collect();
    let reported_units = reported_files.len();

    let mut checkpoint_files_set = BTreeSet::new();
    for checkpoint in verified_checkpoints {
        for row in &checkpoint.rows {
            if row["status"].as_str() == Some("data_only") {
                continue;
            }
            if let Some(file) = non_empty_str(row.get("file")) {
                checkpoint_files_set.insert(file);
            }
        }
    }
    let missing_checkpoint_files: Vec<String> = checkpoint_files_set
        .difference(&reported_files_set)
        .cloned()
        .collect();

    let declared_total_units = document["unit_coverage"]["total_units"]
        .as_u64()
        .or_else(|| document["total_units"].as_u64())
        .and_then(|value| usize::try_from(value).ok());
    let total_units = declared_total_units
        .or_else(|| (!checkpoint_files_set.is_empty()).then_some(checkpoint_files_set.len()));

    // Detect an explicit subset selection from the report or its sidecars.
    let selection_record = document
        .get("unit_selection")
        .or_else(|| document.get("selection"))
        .filter(|value| is_subset_selection_object(value))
        .or_else(|| {
            document
                .get("unit_coverage")
                .filter(|value| is_subset_selection_object(value))
        })
        .or_else(|| {
            invocation
                .as_ref()
                .and_then(|inv| inv.get("selection"))
                .filter(|value| is_subset_selection_object(value))
        })
        .or_else(|| {
            contracts_sidecar
                .as_ref()
                .and_then(|doc| doc.get("unit_selection"))
                .filter(|value| is_subset_selection_object(value))
        })
        .or_else(|| {
            assumptions_sidecar
                .as_ref()
                .and_then(|doc| doc.get("unit_selection"))
                .filter(|value| is_subset_selection_object(value))
        });

    let selection_name = selection_record.and_then(|sel| {
        non_empty_str(sel.get("scope_name")).or_else(|| non_empty_str(sel.get("name")))
    });
    let selection_files = selection_record
        .map(collect_selection_files)
        .unwrap_or_default();

    // Check scope compatibility (fail-closed on any contradiction).
    let doc_explicit_profile = non_empty_str(document.get("semantic_profile"))
        .or_else(|| non_empty_str(document.get("profile")));
    let inv_explicit_profile = invocation.as_ref().and_then(|inv| {
        non_empty_str(inv.get("semantic_profile")).or_else(|| non_empty_str(inv.get("profile")))
    });

    let mut mismatch_reason: Option<String> = None;
    if let (Some(doc_prof), Some(inv_prof)) = (&doc_explicit_profile, &inv_explicit_profile)
        && doc_prof != inv_prof
    {
        mismatch_reason = Some(format!(
            "host report semantic_profile `{doc_prof}` disagrees with sibling invocation record `{inv_prof}`"
        ));
    }
    if mismatch_reason.is_none()
        && let Some(doc_rev) = non_empty_str(document.get("source_revision"))
    {
        if let Some(inv_rev) = invocation
            .as_ref()
            .and_then(|inv| non_empty_str(inv.get("source_revision")))
            && doc_rev != inv_rev
        {
            mismatch_reason = Some(format!(
                "host report source_revision `{doc_rev}` disagrees with sibling invocation record `{inv_rev}`"
            ));
        } else if let Some(cp_rev) = checkpoint_identity
            .revision
            .as_deref()
            .filter(|rev| !rev.is_empty())
            && doc_rev != cp_rev
        {
            mismatch_reason = Some(format!(
                "host report source_revision `{doc_rev}` disagrees with verified checkpoint revision `{cp_rev}`"
            ));
        }
    }
    if mismatch_reason.is_none()
        && let Some(total) = declared_total_units
        && total < reported_units
    {
        mismatch_reason = Some(format!(
            "host report declares total_units={total} which is fewer than reported_units={reported_units}"
        ));
    }
    if mismatch_reason.is_none()
        && !selection_files.is_empty()
        && let Some(extra) = reported_files_set.difference(&selection_files).next()
    {
        mismatch_reason = Some(format!(
            "host report includes unit `{extra}` outside its declared unit selection"
        ));
    }

    // Classify unit coverage (whole vs named partial vs unnamed partial).
    let is_partial = selection_record.is_some()
        || !missing_checkpoint_files.is_empty()
        || declared_total_units.is_some_and(|total| total > reported_units);
    let coverage = if !is_partial {
        HostCoverageKind::Whole
    } else if let Some(scope_name) = selection_name {
        HostCoverageKind::PartialNamed { scope_name }
    } else if !missing_checkpoint_files.is_empty() {
        HostCoverageKind::PartialUnnamed {
            reason: format!(
                "host report covers {reported_units} of {} checkpoint unit(s) without a named partial scope (missing e.g. `{}`)",
                checkpoint_files_set.len(),
                missing_checkpoint_files[0]
            ),
        }
    } else if let Some(total) = declared_total_units.filter(|total| *total > reported_units) {
        HostCoverageKind::PartialUnnamed {
            reason: format!(
                "host report covers {reported_units} of {total} unit(s) without a named partial scope"
            ),
        }
    } else {
        HostCoverageKind::PartialUnnamed {
            reason: "host report carries a subset selection with no named partial scope".into(),
        }
    };

    // Build the preserved verdict tuple (AGENTS.md invariant 2).
    let property = non_empty_str(document.get("property"))
        .or_else(|| first_component.map(|component| component.property.clone()))
        .unwrap_or_else(|| crate::report_components::PROPERTY.to_owned());

    let explicit_semantic_profile = doc_explicit_profile.or(inv_explicit_profile);
    let semantic_profile = explicit_semantic_profile
        .clone()
        .or_else(|| {
            invocation
                .as_ref()
                .and_then(|inv| non_empty_str(inv.get("mode")))
        })
        .or_else(|| {
            invocation
                .as_ref()
                .and_then(|inv| non_empty_str(inv.get("profile_directory")))
        })
        .or_else(|| {
            (!libraries.is_empty()).then(|| libraries.into_iter().collect::<Vec<_>>().join(","))
        })
        .unwrap_or_else(|| "unrecorded".to_owned());

    let scope = non_empty_str(document.get("scope"))
        .or_else(|| first_component.map(|component| component.verdict.scope.clone()))
        .unwrap_or_else(|| "unrecorded".to_owned());

    let bounds = non_empty_str(document.get("bounds"))
        .or_else(|| first_component.map(|component| component.verdict.bounds.clone()))
        .unwrap_or_else(|| {
            if document.get("scope").and_then(Value::as_str).is_some() {
                "existing gateway budgets; no new hypothesis discharge".to_owned()
            } else {
                "unrecorded".to_owned()
            }
        });

    let mut assumptions = BTreeSet::new();
    match document.get("assumptions") {
        Some(Value::Array(items)) => {
            for item in items {
                if let Some(text) = non_empty_str(Some(item)) {
                    assumptions.insert(text);
                }
            }
        }
        Some(Value::Object(map)) => {
            for (key, value) in map {
                if let Some(text) = value.as_str() {
                    assumptions.insert(format!("{key}={text}"));
                } else {
                    assumptions.insert(format!("{key}={value}"));
                }
            }
        }
        _ => {}
    }
    if let Some(mode) = non_empty_str(document.pointer("/evidence/mode")) {
        assumptions.insert(format!("evidence_mode={mode}"));
    }
    if let Some(inv) = &invocation {
        for rule in inv["gateway_rules_off"].as_array().into_iter().flatten() {
            if let Some(rule) = non_empty_str(Some(rule)) {
                assumptions.insert(format!("gateway_rules_off={rule}"));
            }
        }
        if inv
            .get("assumed_configuration")
            .is_some_and(|value| !value.is_null())
        {
            assumptions.insert("assumed-configuration".to_owned());
        }
    }
    match &coverage {
        HostCoverageKind::PartialNamed { scope_name } => {
            assumptions.insert(format!("unit_selection={scope_name}"));
        }
        HostCoverageKind::PartialUnnamed { .. } => {
            assumptions.insert("unit_selection=unnamed".to_owned());
        }
        HostCoverageKind::Whole => {}
    }
    if let Some(sidecar) = &components_sidecar {
        for component in sidecar.contribution.components() {
            assumptions.extend(component.verdict.assumptions.iter().cloned());
        }
    }

    let evidence_version = non_empty_str(document.get("evidence_version"))
        .or_else(|| {
            document
                .get("evidence_version")
                .and_then(Value::as_u64)
                .map(|v| v.to_string())
        })
        .or_else(|| first_component.map(|component| component.verdict.evidence_version.clone()))
        .or_else(|| {
            document
                .get("schema_version")
                .and_then(Value::as_u64)
                .map(|v| format!("qcore-audit-report.v{v}"))
        })
        .unwrap_or_else(|| "unrecorded".to_owned());

    let unit_coverage = HostUnitCoverage {
        reported_units,
        total_units,
        reported_files,
        missing_checkpoint_files,
        coverage,
    };
    let verdict_tuple = HostVerdictTuple {
        property,
        semantic_profile,
        scope,
        bounds,
        assumptions,
        evidence_version,
    };
    let mut scope_record = HostReportScope {
        status: "whole",
        verdict_tuple,
        unit_coverage,
        mismatch_reason,
        explicit_semantic_profile,
    };
    scope_record.status = match scope_record.scope_class() {
        HostScopeClass::WholeCompatible => "whole",
        HostScopeClass::PartialScoped => "partial_scoped",
        HostScopeClass::FailClosedUnknown => {
            if scope_record.mismatch_reason.is_some() {
                "mismatch"
            } else {
                "partial_unnamed"
            }
        }
    };
    scope_record
}

/// Apply [`HostReportScope`] to parsed host unit verdicts: a scope mismatch
/// joins every host row with `Unknown` (`host-report-scope-mismatch`); whole
/// and compatible partial reports keep their per-unit host verdicts.
#[must_use]
pub fn apply_host_report_scope_to_host(
    host: BTreeMap<String, ReasonedVerdict>,
    scope: &HostReportScope,
) -> BTreeMap<String, ReasonedVerdict> {
    let Some(reason) = &scope.mismatch_reason else {
        return host;
    };
    let downgrade = ReasonedVerdict::unknown(
        ReasonCategory::ProviderFailure,
        format!("host-report-scope-mismatch: {reason}"),
    )
    .expect("provider failure is an analyser category");
    host.into_iter()
        .map(|(file, verdict)| (file, verdict.join(downgrade.clone())))
        .collect()
}

/// Fail closed when a subcommand claim targeting a host-report artifact
/// declares an explicit `semantic_profile` that disagrees with the host
/// report's explicitly declared `semantic_profile`.
#[must_use]
pub fn apply_host_report_scope_to_claim(
    claim: &VerdictClaim,
    mut contribution: Contribution,
    host: &BTreeMap<String, ReasonedVerdict>,
    scope: Option<&HostReportScope>,
) -> Contribution {
    let Some(scope) = scope else {
        return contribution;
    };
    let Some(host_profile) = scope.explicit_semantic_profile.as_deref() else {
        return contribution;
    };
    if host.contains_key(&claim.artifact)
        && !claim.semantic_profile.is_empty()
        && claim.semantic_profile != host_profile
    {
        let downgrade = ReasonedVerdict::unknown(
            ReasonCategory::ProviderFailure,
            format!(
                "host-report-scope-mismatch: claim semantic_profile `{}` disagrees with host report semantic_profile `{host_profile}`",
                claim.semantic_profile
            ),
        )
        .expect("provider failure is an analyser category");
        contribution.verdict = contribution.verdict.join(downgrade);
    }
    contribution
}

/// Apply [`HostReportScope`] to the subcommand aggregate verdict: an aggregate
/// over an unnamed partial host report or a mismatched scope fails closed to
/// `Unknown`; a whole or named-partial compatible report keeps its aggregate
/// (with `aggregate_scope` naming the partial scope).
#[must_use]
pub fn apply_host_report_scope_to_aggregate(
    aggregate: Option<ReasonedVerdict>,
    scope: Option<&HostReportScope>,
) -> Option<ReasonedVerdict> {
    let (Some(aggregate), Some(scope)) = (aggregate, scope) else {
        return aggregate;
    };
    match scope.scope_class() {
        HostScopeClass::WholeCompatible | HostScopeClass::PartialScoped => Some(aggregate),
        HostScopeClass::FailClosedUnknown => {
            let (category, detail) = if let Some(reason) = &scope.mismatch_reason {
                (
                    ReasonCategory::ProviderFailure,
                    format!("host-report-scope-mismatch: {reason}"),
                )
            } else if let HostCoverageKind::PartialUnnamed { reason } =
                &scope.unit_coverage.coverage
            {
                (
                    ReasonCategory::IncompleteObligationCoverage,
                    format!("host-report-scope-partial-unnamed: {reason}"),
                )
            } else {
                (
                    ReasonCategory::IncompleteObligationCoverage,
                    "host-report-scope-partial-unnamed: partial host report without a named scope"
                        .to_owned(),
                )
            };
            let downgrade = ReasonedVerdict::unknown(category, detail).expect("analyser category");
            Some(aggregate.join(downgrade))
        }
    }
}

/// Non-certifying binding validator for subcommand check records
/// (`W45-SUBCOMMAND-CERTIFICATE-ROUTE`, schema `quirin-subcommand-check-record/1`).
pub struct QuirinCheckRecordChecker;

impl QuirinCheckRecordChecker {
    pub const SCHEMA: &'static str = "quirin-subcommand-check-record/1";
}

impl SubcommandCertificateChecker for QuirinCheckRecordChecker {
    fn schema(&self) -> &'static str {
        Self::SCHEMA
    }

    fn verify(
        &self,
        task: &VerificationTask,
        plugin_sha256: &str,
        request_sha256: &str,
        _certificate_sha256: &str,
        certificate_bytes: &[u8],
    ) -> Result<BTreeSet<String>, String> {
        let doc: Value = serde_json::from_slice(certificate_bytes)
            .map_err(|error| format!("malformed certificate JSON: {error}"))?;
        let schema = doc
            .get("schema")
            .and_then(Value::as_str)
            .ok_or("certificate missing `schema`")?;
        if schema != Self::SCHEMA {
            return Err(format!("unexpected certificate schema `{schema}`"));
        }
        let rec_plugin = doc
            .get("plugin_sha256")
            .and_then(Value::as_str)
            .ok_or("certificate missing `plugin_sha256`")?;
        if rec_plugin != plugin_sha256 {
            return Err("certificate `plugin_sha256` does not bind to executed plugin".into());
        }
        let rec_request = doc
            .get("request_sha256")
            .and_then(Value::as_str)
            .ok_or("certificate missing `request_sha256`")?;
        if rec_request != request_sha256 {
            return Err("certificate `request_sha256` does not bind to this request".into());
        }
        let rec_artifact = doc
            .get("artifact")
            .and_then(Value::as_str)
            .ok_or("certificate missing `artifact`")?;
        if rec_artifact != task.unit.translation_unit {
            return Err(format!(
                "certificate artifact `{rec_artifact}` does not match claim `{}`",
                task.unit.translation_unit
            ));
        }
        let status = doc
            .get("status")
            .and_then(Value::as_str)
            .ok_or("certificate missing `status`")?;
        if status != "Safe" {
            return Err(format!("certificate status `{status}` is not `Safe`"));
        }
        let obligations = doc
            .get("obligations_discharged")
            .and_then(Value::as_array)
            .ok_or("certificate missing `obligations_discharged` array")?;
        let mut discharged = BTreeSet::new();
        for item in obligations {
            let id = item
                .as_str()
                .ok_or("certificate `obligations_discharged` entry must be a string")?;
            discharged.insert(id.to_owned());
        }
        Ok(discharged)
    }
}

/// Host-held C11 source pinned before subcommand dispatch for independent
/// semantic replay (`quirin-subcommand-c11-custody-replay/1`).
///
/// The plugin never supplies or selects the C11 source text; it only supplies
/// a digest-bound certificate naming the audited function, its claimed
/// resource summary modes, and the SHA-256 of the source it analysed. The
/// trusted core replays `source_c11` directly with an empty contract
/// environment and verifies that the core-inferred summary agrees with the
/// certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedC11Source {
    /// Expected C function symbol bound to this artifact.
    pub function: String,
    /// Self-contained C11 source text held by the host prior to plugin dispatch.
    pub source_c11: String,
    /// SHA-256 hex digest of `source_c11`, computed by the host.
    pub source_sha256: String,
}

impl PinnedC11Source {
    /// Construct a host-pinned C11 source with its SHA-256 digest computed by
    /// the host.
    #[must_use]
    pub fn new(function: impl Into<String>, source_c11: impl Into<String>) -> Self {
        let source_c11 = source_c11.into();
        let source_sha256 = sha256_hex(source_c11.as_bytes());
        Self {
            function: function.into(),
            source_c11,
            source_sha256,
        }
    }
}

/// Wire payload for `quirin-subcommand-c11-custody-replay/1` certificates.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuirinC11CustodyCertificate {
    pub schema: String,
    pub plugin_sha256: String,
    pub request_sha256: String,
    pub artifact: String,
    pub function: String,
    pub source_sha256: String,
    pub status: String,
    pub parameters: Vec<ResourceParameterMode>,
    pub result: ResourceReturnMode,
    pub obligations_discharged: BTreeSet<String>,
}

/// Trusted-core independent semantic replay checker for bounded C11 custody
/// claims from external subcommand plugins (`quirin-subcommand-c11-custody-replay/1`).
///
/// Fail-closed:
/// - Only artifacts explicitly pinned by the host in `pinned_sources` before
///   dispatch can be certified; any unpinned artifact is rejected (`QP009` ->
///   `Unknown`).
/// - Certificate JSON must strictly match schema
///   `quirin-subcommand-c11-custody-replay/1` with no unknown fields, matching
///   `plugin_sha256`, `request_sha256`, `artifact`, `function`,
///   `source_sha256`, `status == "Safe"`, and exact `obligations_discharged`.
/// - The trusted core independently runs `analyze_unrestricted_c11` (with an
///   empty contract environment) and `check_legacy_safety_certificate_for` on
///   the host-held `source_c11`, rejecting preprocessing/linkage constructs,
///   residual premises, multi-branch CFGs, or any discrepancy between the
///   claimed resource modes and the core-inferred `InferredValidated` summary.
#[derive(Clone, Debug, Default)]
pub struct QuirinC11CustodyReplayChecker {
    pinned_sources: BTreeMap<String, PinnedC11Source>,
}

impl QuirinC11CustodyReplayChecker {
    pub const SCHEMA: &'static str = "quirin-subcommand-c11-custody-replay/1";

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_pinned_source(
        mut self,
        artifact: impl Into<String>,
        source: PinnedC11Source,
    ) -> Self {
        self.pinned_sources.insert(artifact.into(), source);
        self
    }
}

impl SubcommandCertificateChecker for QuirinC11CustodyReplayChecker {
    fn independently_replays(&self) -> bool {
        true
    }

    fn schema(&self) -> &'static str {
        Self::SCHEMA
    }

    fn verify(
        &self,
        task: &VerificationTask,
        plugin_sha256: &str,
        request_sha256: &str,
        _certificate_sha256: &str,
        certificate_bytes: &[u8],
    ) -> Result<BTreeSet<String>, String> {
        let cert: QuirinC11CustodyCertificate = serde_json::from_slice(certificate_bytes)
            .map_err(|error| format!("malformed C11 custody certificate JSON: {error}"))?;
        if cert.schema != Self::SCHEMA {
            return Err(format!("unexpected certificate schema `{}`", cert.schema));
        }
        if plugin_sha256.is_empty() || cert.plugin_sha256 != plugin_sha256 {
            return Err("certificate `plugin_sha256` does not bind to executed plugin".into());
        }
        if request_sha256.is_empty() || cert.request_sha256 != request_sha256 {
            return Err("certificate `request_sha256` does not bind to this request".into());
        }
        if cert.artifact != task.unit.translation_unit {
            return Err(format!(
                "certificate artifact `{}` does not match claim `{}`",
                cert.artifact, task.unit.translation_unit
            ));
        }
        if cert.status != "Safe" {
            return Err(format!(
                "certificate status `{}` is not `Safe`",
                cert.status
            ));
        }
        let Some(pinned) = self.pinned_sources.get(&task.unit.translation_unit) else {
            return Err(format!(
                "artifact `{}` has no host-pinned C11 source for independent replay",
                task.unit.translation_unit
            ));
        };
        if pinned.function.is_empty() || cert.function != pinned.function {
            return Err(format!(
                "certificate function `{}` does not match pinned function `{}`",
                cert.function, pinned.function
            ));
        }
        if task.unit.translation_unit.contains(':')
            && claim_callee_symbol(&task.unit.translation_unit) != pinned.function
        {
            return Err(format!(
                "artifact `{}` symbol `{}` does not match pinned function `{}`",
                task.unit.translation_unit,
                claim_callee_symbol(&task.unit.translation_unit),
                pinned.function
            ));
        }
        if sha256_hex(pinned.source_c11.as_bytes()) != pinned.source_sha256
            || cert.source_sha256 != pinned.source_sha256
        {
            return Err("certificate `source_sha256` does not match the host-pinned source".into());
        }
        let source = pinned.source_c11.as_str();
        // Anonymous, self-contained C11. Refuse preprocessing (including
        // digraphs and trigraphs), linkage-changing constructs and macros.
        if source.contains(['#', '\\', '\0'])
            || source.contains("%:")
            || source.contains("??")
            || source.contains("__")
            || source.contains("_Pragma")
            || source
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|word| matches!(word, "inline" | "static" | "asm"))
        {
            return Err("unsupported preprocessing or linkage in replay source".into());
        }
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let expected = legacy_certificate_expected_context(&unit)
            .map_err(|error| format!("could not establish replay scope: {error:?}"))?;
        let empty = ResourceContracts::default();
        let UnrestrictedLegacyResult::Safe(legacy_cert) =
            analyze_unrestricted_c11(&unit, &pinned.function, &empty)
                .map_err(|error| format!("independent C11 replay failed: {error:?}"))?
        else {
            return Err(
                "independent C11 replay produced no complete Safe custody certificate".into(),
            );
        };
        check_legacy_safety_certificate_for(&legacy_cert, &expected)?;
        if legacy_cert.contracts != empty
            || !legacy_cert.summary.functions.contains_key(&pinned.function)
            || legacy_cert.summary.functions.values().any(|row| {
                !row.null_premises.is_empty()
                    || !row.lifetime_effects.is_empty()
                    || !row.rule_obligations.is_empty()
                    || !row.diagnostics.is_empty()
                    || row.cfg.nodes.iter().any(|node| node.successors.len() > 1)
            })
        {
            return Err(
                "independent C11 replay requires additional premises, diagnostics or multiple paths"
                    .into(),
            );
        }
        let claimed = ResourceFunctionContract::new(cert.parameters, cert.result);
        let inferred =
            ResourceSummaryRecord::new(&pinned.function, ContractTrust::InferredValidated, claimed);
        if !legacy_cert.summaries.contains(&inferred) {
            return Err(format!(
                "claimed resource modes for `{}` do not match independently inferred summary",
                pinned.function
            ));
        }
        Ok(cert.obligations_discharged)
    }
}

/// Derive a core [`VerificationTask`] from a subcommand claim tuple.
#[must_use]
pub fn task_for_subcommand_claim(
    claim: &VerdictClaim,
    plugin_sha256: &str,
    request_sha256: &str,
) -> VerificationTask {
    let unit = UnitIdentity {
        translation_unit: claim.artifact.clone(),
        source_digest: request_sha256.to_owned(),
        build_digest: plugin_sha256.to_owned(),
    };
    let target = TargetProfile {
        library: claim.property.clone(),
        revision: "subcommand".into(),
        profile: claim.scope.clone(),
        dialect: "c11".into(),
        platform: std::env::consts::OS.into(),
        backend: "subcommand-plugin".into(),
    };
    let obligation_id = format!("{}::{}", claim.artifact, claim.property);
    VerificationTask {
        task_version: 1,
        unit,
        target,
        semantic_profile: claim.property.clone(),
        contract_sources: BTreeMap::new(),
        bounds: TaskBounds::single_path(),
        assumptions: BTreeMap::new(),
        evidence_version: 2,
        obligations: vec![Obligation {
            obligation_id,
            capability: VerifierCapability::ResourceContracts,
            property: ObligationProperty::CustodyDischarged,
            subject: ObligationSubject::Unit,
            scope: ObligationScope::WholeUnit,
            bounds: TaskBounds::single_path(),
            assumptions: BTreeMap::new(),
            evidence_version: 2,
        }],
        derivation_incomplete: Vec::new(),
    }
}

/// A claim, classified as the firewall classifies a checker plugin's answer.
/// Delegates to [`classify_claim_with_checkers`] with no registered checkers.
#[must_use]
pub fn classify_claim(claim: &VerdictClaim) -> PluginClaim {
    classify_claim_with_checkers(claim, &[], "subcommand", "", "", &[])
}

/// Classify a subcommand claim using trusted-core [`SubcommandCertificateChecker`]s
/// (`W45-SUBCOMMAND-CERTIFICATE-ROUTE`).
///
/// - `Safe` with no certificates -> `UncertifiedSafe (QP008)` -> `Pending`.
/// - `Safe` with certificates whose schema matches no registered checker -> `UncertifiedSafe (QP016)` -> `Pending`.
/// - `Safe` with a certificate missing from verified artifacts, unreadable, unbound, or refuted -> `Failure (QP009)` -> `Unknown`.
/// - `Safe` with a certificate replayed by a matching trusted-core checker -> `CertifiedSafe(CoreCertificate)` -> `Safe`.
#[must_use]
pub fn classify_claim_with_checkers(
    claim: &VerdictClaim,
    artifacts: &[VerifiedArtifact],
    plugin_name: &str,
    plugin_sha256: &str,
    request_sha256: &str,
    checkers: &[&dyn SubcommandCertificateChecker],
) -> PluginClaim {
    match claim.verdict {
        ProposedVerdict::Safe if claim.certificates.is_empty() => PluginClaim::UncertifiedSafe {
            code: "QP008".into(),
            reason: "the claim offers no certificate".into(),
        },
        ProposedVerdict::Safe => {
            if checkers.is_empty() {
                return PluginClaim::UncertifiedSafe {
                    code: "QP016".into(),
                    reason: format!(
                        "the claim offers {} certificate reference(s), and no trusted-core checker \
                         accepts a subcommand plugin's certificate",
                        claim.certificates.len()
                    ),
                };
            }
            let task = task_for_subcommand_claim(claim, plugin_sha256, request_sha256);
            let sanitized_name: String = plugin_name
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() {
                        ch.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            let plugin_id = PluginId::new(format!("quirin.subcommand.{sanitized_name}"))
                .unwrap_or_else(|_| {
                    PluginId::new("quirin.subcommand.plugin").expect("static plugin id")
                });
            let mut saw_unrecognized_schema = false;
            for cert_ref in &claim.certificates {
                let kind_checker = checkers
                    .iter()
                    .find(|checker| checker.schema() == cert_ref.kind);
                let Some(artifact) = artifacts.iter().find(|artifact| {
                    (artifact.path == cert_ref.path || artifact.relative == cert_ref.path)
                        && artifact.sha256 == cert_ref.sha256
                }) else {
                    if kind_checker.is_some() {
                        return PluginClaim::Failure {
                            code: "QP009".into(),
                            reason: format!(
                                "referenced certificate `{}` (sha256 `{}`) is not a verified output artifact",
                                cert_ref.path, cert_ref.sha256
                            ),
                        };
                    }
                    saw_unrecognized_schema = true;
                    continue;
                };
                let bytes = match fs::read(&artifact.path) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        return PluginClaim::Failure {
                            code: "QP009".into(),
                            reason: format!(
                                "referenced certificate `{}` could not be read: {error}",
                                artifact.path
                            ),
                        };
                    }
                };
                let schema = serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .and_then(|doc| doc.get("schema").and_then(Value::as_str).map(str::to_owned));
                let checker = schema
                    .as_deref()
                    .and_then(|schema| checkers.iter().find(|checker| checker.schema() == schema))
                    .or(kind_checker);
                let Some(checker) = checker else {
                    saw_unrecognized_schema = true;
                    continue;
                };
                return certify_subcommand_claim(
                    &plugin_id,
                    VerifierCapability::ResourceContracts,
                    &task,
                    plugin_sha256,
                    request_sha256,
                    &artifact.sha256,
                    &bytes,
                    *checker,
                );
            }
            if saw_unrecognized_schema {
                PluginClaim::UncertifiedSafe {
                    code: "QP016".into(),
                    reason: format!(
                        "the claim offers {} certificate reference(s), and no trusted-core checker \
                         matches their schema",
                        claim.certificates.len()
                    ),
                }
            } else {
                PluginClaim::UncertifiedSafe {
                    code: "QP008".into(),
                    reason: "the claim offers no certificate".into(),
                }
            }
        }
        ProposedVerdict::Unsafe => PluginClaim::UnvalidatedUnsafe {
            code: "QP010".into(),
            reason: "unverified provider allegation: no trusted-core counterexample checker \
                     validates a subcommand plugin's witness"
                .into(),
        },
        ProposedVerdict::Unknown => PluginClaim::Undecided {
            diagnostics: vec![PluginDiagnostic {
                code: "plugin-unknown".into(),
                message: claim.reason.clone(),
                fact_id: None,
            }],
        },
    }
}

/// The source label of the host's verdicts (`--audit-report` rows).
pub const HOST_SOURCE: &str = "audit-report";

/// The result: each row the join of the host's verdict for its artifact, the
/// run's verdict and the classified claims about it; and the join of every
/// row and the run — or `None` when a completed run has no row at all, so a
/// run that claims nothing publishes no verdict (never a vacuous `Safe`).
#[must_use]
pub fn join(
    host: &BTreeMap<String, ReasonedVerdict>,
    run: &ReasonedVerdict,
    claims: &[(String, ReasonedVerdict)],
) -> (BTreeMap<String, ReasonedVerdict>, Option<ReasonedVerdict>) {
    let record = |kind, verdict: &ReasonedVerdict| Contribution {
        source: Source::new(kind, "test"),
        answer: None,
        verdict: verdict.clone(),
    };
    let claims = claims
        .iter()
        .map(|(artifact, verdict)| (artifact.clone(), record(SourceKind::Plugin, verdict)))
        .collect::<Vec<_>>();
    let (rows, aggregate) = compose_rows(host, &record(SourceKind::Run, run), &claims);
    let rows = rows
        .into_iter()
        .map(|(artifact, records)| (artifact, compose(&records)))
        .collect();
    (rows, aggregate)
}

/// [`join`], keeping every row's records (card
/// W48-PLUGIN-VERDICT-PRESERVATION): per artifact, the host's verdict for it
/// (source [`HOST_SOURCE`]), the run's record and each claim's, in that
/// order. A row's published verdict is [`compose`] of its records; the
/// aggregate is the join of every row and the run, `None` as in [`join`].
#[must_use]
pub fn compose_rows(
    host: &BTreeMap<String, ReasonedVerdict>,
    run: &Contribution,
    claims: &[(String, Contribution)],
) -> (BTreeMap<String, Vec<Contribution>>, Option<ReasonedVerdict>) {
    let mut rows: BTreeMap<String, Vec<Contribution>> = host
        .iter()
        .map(|(artifact, verdict)| {
            let host = Contribution {
                source: Source::new(SourceKind::Host, HOST_SOURCE),
                answer: None,
                verdict: verdict.clone(),
            };
            (artifact.clone(), vec![host, run.clone()])
        })
        .collect();
    for (artifact, claim) in claims {
        rows.entry(artifact.clone())
            .or_insert_with(|| vec![run.clone()])
            .push(claim.clone());
    }
    if rows.is_empty() && run.verdict.verdict().is_safe() {
        return (rows, None);
    }
    let aggregate = ReasonedVerdict::fold(rows.values().map(|records| compose(records)))
        .join(run.verdict.clone());
    (rows, Some(aggregate))
}

/// Extract the bound C callee symbol from a subcommand claim's `artifact`
/// identifier (`SUBCOMMAND-CLAIMS-INTO-AUDIT-ROWS`).
///
/// Supports `openssl@3.0.15::SSL_CTX_new` (`::`-delimited), `libcurl:curl_easy_init`
/// (`:`-delimited), and bare symbol names (`SSL_CTX_new`).
#[must_use]
pub fn claim_callee_symbol(artifact: &str) -> &str {
    if let Some((_, symbol)) = artifact.rsplit_once("::") {
        symbol
    } else if let Some((_, symbol)) = artifact.rsplit_once(':') {
        symbol
    } else {
        artifact
    }
}

/// A classified subcommand claim bound to a C callee symbol for composing into
/// audit report function and unit rows (`SUBCOMMAND-CLAIMS-INTO-AUDIT-ROWS`).
#[derive(Clone, Debug)]
pub struct BoundSubcommandClaim {
    pub artifact: String,
    pub property: String,
    pub contribution: Contribution,
}

/// Compose subcommand plugin claims into an `--audit-report`'s function and
/// unit rows keyed by applied contracts (`contract_dependencies.declarations`),
/// preserving every record per contract specification §C11.3
/// (`SUBCOMMAND-CLAIMS-INTO-AUDIT-ROWS`).
///
/// - Monotonic join (`Safe < Pending < Unknown < Unsafe`): never lowers a host
///   function or unit verdict.
/// - Preserves `host_status` on linked functions and `host_verdict` on linked
///   or trust-downgraded units, appending full C11.3 entries to `plugin_links`.
/// - When `host_trust` is `Unbound` or `Tampered`, joins every unit and
///   function status with `Unknown` before returning.
#[must_use]
pub fn compose_audit_report_rows(
    audit_report: &Value,
    host_trust: Option<&HostReportTrust>,
    plugin_label: &str,
    run: &Contribution,
    claims: &[BoundSubcommandClaim],
) -> Value {
    compose_audit_report_rows_with_scope(audit_report, host_trust, None, plugin_label, run, claims)
}

/// [`compose_audit_report_rows`], also carrying and enforcing [`HostReportScope`]
/// (`SUBCOMMAND-HOST-REPORT-SCOPE`): records `host_report_scope` on the composed
/// output and downgrades rows to `Unknown` on scope mismatch.
#[must_use]
pub fn compose_audit_report_rows_with_scope(
    audit_report: &Value,
    host_trust: Option<&HostReportTrust>,
    host_scope: Option<&HostReportScope>,
    plugin_label: &str,
    run: &Contribution,
    claims: &[BoundSubcommandClaim],
) -> Value {
    use qcore_schemas::verdict::Verdict;

    let mut by_symbol: BTreeMap<&str, Vec<&BoundSubcommandClaim>> = BTreeMap::new();
    for claim in claims {
        let symbol = claim_callee_symbol(&claim.artifact);
        if !symbol.is_empty() {
            by_symbol.entry(symbol).or_default().push(claim);
        }
    }

    let trust_downgrade = match host_trust {
        Some(HostReportTrust::Unbound { reason }) => Some(format!("host-report-unbound: {reason}")),
        Some(HostReportTrust::Tampered { reason }) => {
            Some(format!("host-report-tampered: {reason}"))
        }
        _ => host_scope
            .and_then(|scope| scope.mismatch_reason.as_ref())
            .map(|reason| format!("host-report-scope-mismatch: {reason}")),
    };

    let run_verdict = run.verdict.verdict();
    let mut composed_units = Vec::new();
    let mut composed_unit_count = 0usize;
    let mut composed_function_count = 0usize;
    let mut counts = BTreeMap::<&'static str, u64>::new();
    for verdict in Verdict::ALL {
        counts.insert(verdict.as_str(), 0);
    }

    for unit in audit_report["units"].as_array().into_iter().flatten() {
        let mut row = unit.clone();
        let Some(unit_verdict) = row["status"]
            .as_str()
            .and_then(|status| status.parse::<Verdict>().ok())
        else {
            composed_units.push(row);
            continue;
        };
        let mut joined_unit = unit_verdict;
        let mut unit_linked = false;
        let mut link_reasons: Vec<(Verdict, String, Option<String>)> = Vec::new();

        if let Some(reason) = &trust_downgrade {
            if row.get("host_verdict").is_none() {
                row["host_verdict"] = json!({
                    "status": unit_verdict.as_str(),
                    "reason": row["reason"].clone(),
                    "reason_code": row["reason_code"].clone(),
                });
            }
            joined_unit = joined_unit.join(Verdict::Unknown);
            link_reasons.push((
                Verdict::Unknown,
                reason.clone(),
                Some("provider-failure".into()),
            ));
        }

        for function_row in row["functions"].as_array_mut().into_iter().flatten() {
            let Some(own) = function_row["status"]
                .as_str()
                .and_then(|status| status.parse::<Verdict>().ok())
            else {
                continue;
            };
            let mut folded = own;
            if trust_downgrade.is_some() {
                if function_row.get("host_status").is_none() {
                    function_row["host_status"] = json!(own.as_str());
                }
                folded = folded.join(Verdict::Unknown);
            }
            let declarations: BTreeSet<String> =
                function_row["contract_dependencies"]["declarations"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
            let matched: Vec<(&str, &BoundSubcommandClaim)> = declarations
                .iter()
                .filter_map(|callee| {
                    by_symbol
                        .get(callee.as_str())
                        .map(|entries| (callee.as_str(), entries))
                })
                .flat_map(|(callee, entries)| entries.iter().map(move |entry| (callee, *entry)))
                .collect();
            if !matched.is_empty() {
                unit_linked = true;
                composed_function_count += 1;
                if function_row.get("host_status").is_none() {
                    function_row["host_status"] = json!(own.as_str());
                }
                folded = folded.join(run_verdict);
                let mut entries = function_row["plugin_links"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                for (callee, bound) in &matched {
                    let claim_verdict = bound.contribution.verdict.verdict();
                    folded = folded.join(claim_verdict);
                    entries.push(json!({
                        "callee": callee,
                        "plugin": plugin_label,
                        "artifact": bound.artifact,
                        "property": bound.property,
                        "verdict": claim_verdict.as_str(),
                        "reasons": bound.contribution.verdict.reasons(),
                        "answer": bound.contribution.answer,
                    }));
                    if let Some(reason) = bound.contribution.verdict.reasons().first() {
                        link_reasons.push((
                            claim_verdict,
                            reason.detail.clone(),
                            Some(reason.code.clone()),
                        ));
                    }
                }
                if !run_verdict.is_safe()
                    && let Some(reason) = run.verdict.reasons().first()
                {
                    link_reasons.push((
                        run_verdict,
                        reason.detail.clone(),
                        Some(reason.code.clone()),
                    ));
                }
                function_row["plugin_links"] = entries.into();
            }
            if folded != own {
                function_row["status"] = json!(folded.as_str());
            }
            joined_unit = joined_unit.join(folded);
        }

        if unit_linked {
            composed_unit_count += 1;
            if row.get("host_verdict").is_none() {
                row["host_verdict"] = json!({
                    "status": unit_verdict.as_str(),
                    "reason": row["reason"].clone(),
                    "reason_code": row["reason_code"].clone(),
                });
            }
        }
        if joined_unit != unit_verdict {
            row["status"] = json!(joined_unit.as_str());
            if let Some((_, detail, code)) = link_reasons
                .iter()
                .find(|(verdict, _, _)| *verdict == joined_unit)
            {
                row["reason"] = json!(detail);
                row["reason_code"] =
                    crate::report::reason_code_value(code.as_deref().and_then(|c| c.parse().ok()));
            }
        }
        *counts.entry(joined_unit.as_str()).or_default() += 1;
        composed_units.push(row);
    }

    json!({
        "schema_version": 1,
        "host_report_scope": host_scope,
        "composed_units": composed_unit_count,
        "composed_functions": composed_function_count,
        "counts": counts,
        "units": composed_units,
    })
}

/// Why a supervised run stopped short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(unix),
    expect(dead_code, reason = "process supervision is Unix-only")
)]
enum Breach {
    Timeout,
    WallLimit,
    Stdout,
    Stderr,
    Escaped,
}

/// What supervision observed.
#[derive(Debug, Default)]
struct Supervised {
    spawn_error: Option<String>,
    breach: Option<Breach>,
    exit_code: Option<i32>,
    signal: Option<i32>,
    success: bool,
    stdout: Vec<u8>,
    stderr_bytes: u64,
    wall_time_ms: u64,
    /// Wall time the plugin declared as waiting for a gate slot
    /// ([`SLOT_WAIT_MARKER`]) and the quota excluded, at most the limit.
    slot_wait_ms: u64,
}

/// The declared slot-wait time a supervised run accrues: the time between
/// two of the host's polls counts when the marker existed at both, never more
/// than the limit in all. The wall-time deadline is the start plus the quota
/// plus what has accrued.
#[cfg(unix)]
#[derive(Debug)]
struct SlotWaits {
    marker: PathBuf,
    limit: Duration,
    accrued: Duration,
    waiting_since: Option<Instant>,
}

#[cfg(unix)]
impl SlotWaits {
    fn new(output: &Path, limit_ms: u64) -> Self {
        Self {
            marker: output.join(SLOT_WAIT_MARKER),
            limit: Duration::from_millis(limit_ms),
            accrued: Duration::ZERO,
            waiting_since: None,
        }
    }

    /// Observe the marker at `now`.
    fn poll(&mut self, now: Instant) {
        let waiting = self.marker.exists();
        if let Some(since) = self.waiting_since.take() {
            self.accrued = (self.accrued + now.saturating_duration_since(since)).min(self.limit);
        }
        if waiting && self.accrued < self.limit {
            self.waiting_since = Some(now);
        }
    }
}

#[cfg(unix)]
fn kill_group(leader: u32) {
    // The leader is not yet reaped when this runs (see `exited`), so its
    // process-group ID cannot name any other group.
    if let Ok(pgid) = i32::try_from(leader) {
        // SAFETY: `kill` with a negative PID signals that process group only.
        unsafe {
            libc::kill(-pgid, libc::SIGKILL);
        }
    }
}

/// Whether the child exited, without reaping it: a zombie keeps its PID and
/// so its process-group ID reserved while the rest of its group is killed.
#[cfg(target_os = "linux")]
fn exited(child: &mut std::process::Child) -> std::io::Result<bool> {
    let pid = libc::id_t::from(child.id());
    // SAFETY: a zeroed `siginfo_t` is a valid out-parameter for `waitid`.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    // SAFETY: `pid` is this process's own unreaped child; `WNOWAIT` leaves it
    // unreaped.
    let result = unsafe {
        libc::waitid(
            libc::P_PID,
            pid,
            &raw mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    };
    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `waitid` filled `info`; `si_pid` is 0 when nothing has exited.
    Ok(unsafe { info.si_pid() } != 0)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn exited(child: &mut std::process::Child) -> std::io::Result<bool> {
    // Without `waitid(WNOWAIT)` the only probe reaps; the post-exit group
    // kill is then skipped (see `supervise`).
    child.try_wait().map(|status| status.is_some())
}

#[cfg(unix)]
fn supervise(prepared: &Prepared, request: &[u8]) -> Supervised {
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let quotas = prepared.request.quotas;
    let mut observed = Supervised::default();
    let stderr_file = match fs::File::create(&prepared.stderr_log) {
        Ok(file) => file,
        Err(error) => {
            observed.spawn_error = Some(format!("{}: {error}", prepared.stderr_log.display()));
            return observed;
        }
    };
    let mut command = Command::new(&prepared.executable);
    command
        .args(&prepared.request.arguments)
        .env_clear()
        .envs(
            prepared
                .environment
                .iter()
                .map(|(name, value)| (name, value)),
        )
        .current_dir(&prepared.request.output)
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr_file));
    // A marker left in a reused output must not excuse this run's time.
    let mut waits = SlotWaits::new(
        Path::new(&prepared.request.output),
        prepared.slot_wait_limit_ms,
    );
    if let Err(error) = fs::remove_file(&waits.marker)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        observed.spawn_error = Some(format!("{}: {error}", waits.marker.display()));
        return observed;
    }
    let start = Instant::now();
    let quota = Duration::from_millis(quotas.wall_time_ms);
    let wall_limit = Duration::from_millis(prepared.wall_limit_ms);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            observed.spawn_error = Some(error.to_string());
            return observed;
        }
    };
    let leader = child.id();
    if let Some(mut stdin) = child.stdin.take() {
        let request = request.to_vec();
        // A plugin that exits without reading breaks the pipe; its exit
        // status and response then decide.
        std::thread::spawn(move || {
            let _ = stdin.write_all(&request);
        });
    }
    let over = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = std::sync::mpsc::channel();
    if let Some(mut stdout) = child.stdout.take() {
        let over = Arc::clone(&over);
        let limit = quotas.stdout_bytes;
        std::thread::spawn(move || {
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 1 << 16];
            loop {
                match stdout.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(count) => {
                        if buffer.len() as u64 + count as u64 > limit {
                            over.store(true, Ordering::SeqCst);
                            break;
                        }
                        buffer.extend_from_slice(&chunk[..count]);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = sender.send(buffer);
        });
    }
    let stderr_size = || fs::metadata(&prepared.stderr_log).map_or(0, |metadata| metadata.len());
    loop {
        match exited(&mut child) {
            Ok(true) => break,
            Ok(false) => {}
            Err(error) => {
                observed.spawn_error = Some(format!("waiting for the plugin: {error}"));
                kill_group(leader);
                break;
            }
        }
        let now = Instant::now();
        waits.poll(now);
        let breach = if over.load(Ordering::SeqCst) {
            Some(Breach::Stdout)
        } else if stderr_size() > quotas.stderr_bytes {
            Some(Breach::Stderr)
        } else if now >= start + quota + waits.accrued {
            Some(Breach::Timeout)
        } else if now.saturating_duration_since(start) >= wall_limit {
            Some(Breach::WallLimit)
        } else {
            None
        };
        if breach.is_some() {
            observed.breach = breach;
            kill_group(leader);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // Whatever the plugin left running in its group goes with it, so nothing
    // it spawned outlives the run and its output pipe closes.
    if cfg!(target_os = "linux") {
        kill_group(leader);
    }
    match child.wait() {
        Ok(status) => {
            observed.exit_code = status.code();
            observed.signal = status.signal();
            observed.success = status.success();
        }
        Err(error) => observed.spawn_error = Some(format!("reaping the plugin: {error}")),
    }
    match receiver.recv_timeout(Duration::from_secs(2)) {
        Ok(stdout) => observed.stdout = stdout,
        Err(_) => {
            observed.breach.get_or_insert(Breach::Escaped);
        }
    }
    if observed.breach.is_none() {
        if over.load(Ordering::SeqCst) {
            observed.breach = Some(Breach::Stdout);
        } else if stderr_size() > quotas.stderr_bytes {
            observed.breach = Some(Breach::Stderr);
        }
    }
    observed.stderr_bytes = stderr_size();
    observed.wall_time_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    observed.slot_wait_ms = u64::try_from(waits.accrued.as_millis()).unwrap_or(u64::MAX);
    observed
}

#[cfg(not(unix))]
fn supervise(_prepared: &Prepared, _request: &[u8]) -> Supervised {
    Supervised {
        spawn_error: Some(
            "external subcommands need a Unix host: the quota kill is a process-group kill".into(),
        ),
        ..Supervised::default()
    }
}

/// A run's failure, named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunFailure {
    pub code: &'static str,
    pub reason: String,
}

/// Classify what supervision observed: the response and its verified
/// artifacts, or the named failure.
fn classify_run(
    observed: &Supervised,
    prepared: &Prepared,
) -> (Option<Response>, Result<Vec<VerifiedArtifact>, RunFailure>) {
    let quotas = prepared.request.quotas;
    let fail = |code, reason: String| Err(RunFailure { code, reason });
    if let Some(error) = &observed.spawn_error {
        return (None, fail("plugin-spawn", error.clone()));
    }
    match observed.breach {
        Some(Breach::Timeout) => {
            return (
                None,
                fail(
                    "plugin-timeout",
                    format!(
                        "exceeded the wall-time quota of {} ms ({} ms of declared slot waits \
                         excluded, limit {} ms)",
                        quotas.wall_time_ms, observed.slot_wait_ms, prepared.slot_wait_limit_ms
                    ),
                ),
            );
        }
        Some(Breach::WallLimit) => {
            return (
                None,
                fail(
                    "plugin-wall-limit",
                    format!(
                        "ran for {} ms, the overall wall bound (--wall-limit-ms), with {} ms of \
                         declared slot waits excluded from the {} ms analysis quota (slot-wait \
                         limit {} ms)",
                        prepared.wall_limit_ms,
                        observed.slot_wait_ms,
                        quotas.wall_time_ms,
                        prepared.slot_wait_limit_ms
                    ),
                ),
            );
        }
        Some(Breach::Stdout) => {
            return (
                None,
                fail(
                    "plugin-output-limit",
                    format!(
                        "wrote more than the {}-byte standard-output quota",
                        quotas.stdout_bytes
                    ),
                ),
            );
        }
        Some(Breach::Stderr) => {
            return (
                None,
                fail(
                    "plugin-stderr-limit",
                    format!(
                        "wrote more than the {}-byte standard-error quota",
                        quotas.stderr_bytes
                    ),
                ),
            );
        }
        Some(Breach::Escaped) => {
            return (
                None,
                fail(
                    "plugin-escaped-descendant",
                    "its standard output stayed open after its process group was killed: a \
                     descendant left the group"
                        .into(),
                ),
            );
        }
        None => {}
    }
    let parsed = parse_response(&observed.stdout);
    if !observed.success {
        let detail = match &parsed {
            Ok(Response {
                outcome: Outcome::Failed(reason),
                ..
            }) => format!(": {reason}"),
            _ => String::new(),
        };
        let status = observed.exit_code.map_or_else(
            || format!("signal {}", observed.signal.unwrap_or_default()),
            |code| format!("exit {code}"),
        );
        return (
            parsed.ok(),
            fail(
                "plugin-exit",
                format!("the plugin ended with {status}{detail}"),
            ),
        );
    }
    let response = match parsed {
        Ok(response) => response,
        Err(error) => return (None, fail(error.code(), error.to_string())),
    };
    if let Outcome::Failed(reason) = &response.outcome {
        let reason = reason.clone();
        return (Some(response), fail("plugin-reported-failure", reason));
    }
    let output = PathBuf::from(&prepared.request.output);
    let reserved = [
        prepared.report.clone(),
        prepared.report.with_extension("invocation.json"),
        prepared.stderr_log.clone(),
    ];
    match verify_artifacts(&response, &output, &reserved) {
        Ok(artifacts) => (Some(response), Ok(artifacts)),
        Err(error) => (Some(response), fail("plugin-artifact", error)),
    }
}

/// The plugin's identity, as every plugin-sourced verdict carries it.
fn plugin_label(prepared: &Prepared) -> String {
    format!(
        "{}@{}",
        executable_name(&prepared.name),
        &prepared.executable_sha256[..16]
    )
}

/// Run the plugin, classify, join, and write the report and the invocation
/// record. Returns whether the run completed.
///
/// # Errors
///
/// A record that could not be written.
pub fn execute(
    prepared: &Prepared,
    argv: &[String],
    directories: &[PathBuf],
) -> Result<bool, String> {
    let request_bytes = serde_json::to_vec(&prepared.request).map_err(|error| error.to_string())?;
    let observed = supervise(prepared, &request_bytes);
    let (response, classified) = classify_run(&observed, prepared);
    let label = plugin_label(prepared);
    let plugin = json!({
        "name": prepared.name,
        "executable": prepared.executable.display().to_string(),
        "sha256": prepared.executable_sha256,
        "label": label,
    });

    let (run_verdict, artifacts, failure) = match &classified {
        Ok(artifacts) => (ReasonedVerdict::safe(), artifacts.clone(), None),
        Err(failure) => (
            PluginClaim::Failure {
                code: failure.code.into(),
                reason: failure.reason.clone(),
            }
            .verdict(&label),
            Vec::new(),
            Some(failure.clone()),
        ),
    };
    // Claims count only from a completed run; a failed run's claims are
    // recorded and join nothing (the run is `Unknown`, above every Pending).
    let completed = failure.is_none();
    let run = Contribution {
        source: Source::new(SourceKind::Run, label.clone()),
        answer: None,
        verdict: run_verdict,
    };
    let request_sha256 = sha256_hex(&request_bytes);
    let c11_replay_checker = QuirinC11CustodyReplayChecker::default();
    let cert_checkers: [&dyn SubcommandCertificateChecker; 2] =
        [&QuirinCheckRecordChecker, &c11_replay_checker];
    let mut claim_rows = Vec::new();
    let mut joined_claims = Vec::new();
    let mut bound_claims = Vec::new();
    for claim in response.iter().flat_map(|response| &response.claims) {
        let classified = classify_claim_with_checkers(
            claim,
            &artifacts,
            &prepared.name,
            &prepared.executable_sha256,
            &request_sha256,
            &cert_checkers,
        );
        let verdict = classified.verdict(&label);
        claim_rows.push(json!({
            "claim": claim,
            "plugin": plugin,
            "firewall": {
                "claim": claim_kind(&classified),
                "code": classified.code(),
                "verdict": verdict.verdict(),
                "reasons": verdict.reasons(),
            },
            "joined": completed,
        }));
        if completed {
            // Card W48-PLUGIN-VERDICT-PRESERVATION: the row keeps what the
            // plugin proposed and its own reason beside the classification.
            let proposed = match claim.verdict {
                ProposedVerdict::Safe => "Safe",
                ProposedVerdict::Unsafe => "Unsafe",
                ProposedVerdict::Unknown => "Unknown",
            };
            let contribution = Contribution {
                source: Source::new(SourceKind::Plugin, label.clone()),
                answer: Some(Answer::of_claim(proposed, &claim.reason, &classified)),
                verdict,
            };
            let contribution = apply_host_report_scope_to_claim(
                claim,
                contribution,
                &prepared.host,
                prepared.host_report_scope.as_ref(),
            );
            bound_claims.push(BoundSubcommandClaim {
                artifact: claim.artifact.clone(),
                property: claim.property.clone(),
                contribution: contribution.clone(),
            });
            joined_claims.push((claim.artifact.clone(), contribution));
        }
    }
    let composed_audit_rows = prepared.host_report_document.as_ref().map(|document| {
        compose_audit_report_rows_with_scope(
            document,
            prepared.host_report_trust.as_ref(),
            prepared.host_report_scope.as_ref(),
            &label,
            &run,
            &bound_claims,
        )
    });
    let (rows, aggregate) = compose_rows(&prepared.host, &run, &joined_claims);
    let aggregate =
        apply_host_report_scope_to_aggregate(aggregate, prepared.host_report_scope.as_ref());
    let aggregate_scope = prepared
        .host_report_scope
        .as_ref()
        .map(HostReportScope::aggregate_scope_json);
    let run = run.verdict;
    let rows = rows
        .iter()
        .map(|(artifact, records)| {
            let verdict = compose(records);
            json!({
                "artifact": artifact,
                "host": prepared.host.get(artifact).map(|host| {
                    let mut entry = json!({
                        "verdict": host.verdict(),
                        "reasons": host.reasons(),
                    });
                    if let Some(scope) = &prepared.host_report_scope {
                        entry["verdict_tuple"] = json!(scope.verdict_tuple);
                        entry["unit_coverage"] = scope.row_coverage_json();
                    }
                    entry
                }),
                "contributions": records.iter().map(Contribution::to_json).collect::<Vec<_>>(),
                "verdict": verdict.verdict(),
                "reasons": verdict.reasons(),
            })
        })
        .collect::<Vec<_>>();
    let protocol_version = response.as_ref().map(|response| response.protocol_version);
    let run_record = json!({
        "outcome": if completed { "completed" } else { "failed" },
        "code": failure.as_ref().map(|failure| failure.code),
        "reason": failure.as_ref().map(|failure| failure.reason.clone()),
        "verdict": run.verdict(),
        "reasons": run.reasons(),
        "exit_code": observed.exit_code,
        "signal": observed.signal,
        "wall_time_ms": observed.wall_time_ms,
        "slot_wait_ms": observed.slot_wait_ms,
        "analysis_time_ms": observed.wall_time_ms.saturating_sub(observed.slot_wait_ms),
        "wall_time_quota_ms": prepared.request.quotas.wall_time_ms,
        "slot_wait_limit_ms": prepared.slot_wait_limit_ms,
        "wall_limit_ms": prepared.wall_limit_ms,
        "stdout_bytes": observed.stdout.len(),
        "stderr_bytes": observed.stderr_bytes,
        "stderr_log": prepared.stderr_log.display().to_string(),
    });
    let report = json!({
        "schema_version": 1,
        "route": "external-subcommand",
        "meaning": MEANING,
        "plugin": plugin,
        "protocol_version": PROTOCOL_VERSION,
        "response_protocol_version": protocol_version,
        "request": prepared.request,
        "host_report_trust": prepared.host_report_trust,
        "host_report_scope": prepared.host_report_scope,
        "aggregate_scope": aggregate_scope,
        "run": run_record,
        "artifacts": artifacts,
        "diagnostics": response.as_ref().map(|response| response.diagnostics.clone()),
        "claims": claim_rows,
        "rows": rows,
        "composed_audit_rows": composed_audit_rows,
        "verdict": aggregate.as_ref().map(ReasonedVerdict::verdict),
        "reasons": aggregate.as_ref().map(ReasonedVerdict::reasons),
    });
    let mut bytes = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    let report_sha256 = sha256_hex(&bytes);
    fs::write(&prepared.report, bytes)
        .map_err(|error| format!("{}: {error}", prepared.report.display()))?;
    let invocation = json!({
        "schema_version": 1,
        "route": "external-subcommand",
        "argv": argv,
        "cwd": prepared.request.invocation_directory,
        "subcommand": prepared.name,
        "search_path": directories.iter().map(|directory| directory.display().to_string()).collect::<Vec<_>>(),
        "plugin": {
            "name": prepared.name,
            "executable": prepared.executable.display().to_string(),
            "sha256": prepared.executable_sha256,
            "protocol_version": PROTOCOL_VERSION,
            "response_protocol_version": protocol_version,
            "exit_code": observed.exit_code,
            "signal": observed.signal,
        },
        "environment": {
            "cleared": true,
            "passed": prepared.environment.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>(),
        },
        "quotas": prepared.request.quotas,
        "slot_wait_limit_ms": prepared.slot_wait_limit_ms,
        "wall_limit_ms": prepared.wall_limit_ms,
        "output": prepared.request.output,
        "stderr_log": prepared.stderr_log.display().to_string(),
        "request_sha256": request_sha256,
        "report_sha256": report_sha256,
        "host_report_trust": prepared.host_report_trust,
        "host_report_scope": prepared.host_report_scope,
        "aggregate_scope": aggregate_scope,
        "outcome": if completed { "completed" } else { "failed" },
        "verdict": aggregate.as_ref().map(ReasonedVerdict::verdict),
    });
    crate::current_route::write_invocation(&prepared.report, &invocation)?;

    println!(
        "subcommand `{}` ({}): {}; {} artifact(s), {} claim(s); verdict {}",
        prepared.name,
        label,
        failure.as_ref().map_or_else(
            || "completed".to_owned(),
            |failure| format!("failed ({}: {})", failure.code, failure.reason)
        ),
        artifacts.len(),
        claim_rows.len(),
        aggregate.as_ref().map_or_else(
            || "none (no claim, no host row)".to_owned(),
            |aggregate| { aggregate.verdict().to_string() }
        )
    );
    for diagnostic in response.iter().flat_map(|response| &response.diagnostics) {
        println!(
            "  {:?} {}: {}",
            diagnostic.severity, diagnostic.code, diagnostic.message
        );
    }
    println!("report: {}", prepared.report.display());
    Ok(completed)
}

/// What the report means, carried in it.
pub const MEANING: &str = "an external quirin-audit subcommand (card W45-AUDIT-SUBCOMMAND-PLUGINS, contract spec C11.2): a quirin-audit-NAME executable found only on the declared plugin search path, run out of process with a cleared environment, its working directory the declared output, under wall-time and output quotas enforced by a process-group kill; its artifacts are accepted only inside the output with their declared SHA-256; each verdict claim is classified by the checker-plugin firewall (an uncertified Safe or Unsafe is Pending, plugin-claim-uncertified; an Unknown is Unknown) and a spawn failure, timeout, quota breach, nonzero exit, malformed response, protocol-version mismatch, reported failure or unverified artifact makes the run Unknown; each row is the join (Safe < Pending < Unknown < Unsafe) of the host's verdict from --audit-report, the run's and the claims about its artifact, and `verdict` is the join of every row and the run (null when a completed run has no row: no claim publishes no verdict); each row keeps its contributions (card W48-PLUGIN-VERDICT-PRESERVATION: the host's, the run's and each joined claim's source, the plugin's proposal and reason, verdict and reasons), and its verdict and reasons are their join";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_options_and_builtins_are_told_apart() {
        assert!(claims("libevent"));
        assert!(claims("--plugin-path"));
        assert!(claims("--list-plugins"));
        assert!(!claims("plugin"));
        assert!(!claims("prepare"));
        assert!(!claims("config.json"));
        assert!(!claims("./config"));
        assert!(!claims("--jobs"));
        assert!(!is_subcommand_name("-x"));
        assert!(!is_subcommand_name("Upper"));
        assert!(!is_subcommand_name(""));
    }

    #[test]
    fn every_builtin_of_main_is_listed() {
        let main = include_str!("main.rs");
        let mut found = std::collections::BTreeSet::new();
        for piece in main.split("path == \"").skip(1) {
            if let Some(end) = piece.find('"') {
                found.insert(piece[..end].to_owned());
            }
        }
        // An option spelling of a built-in (`--pipeline`) is no subcommand
        // name; it only has to be one no external executable can take.
        found.retain(|name| {
            let option = name.starts_with('-');
            assert!(
                !option || (!claims(name) && !is_subcommand_name(name)),
                "{name}"
            );
            !option
        });
        let listed: std::collections::BTreeSet<String> =
            BUILTINS.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(found, listed);
    }

    #[test]
    fn arguments_after_the_name_are_verbatim() {
        let options = parse(&[
            "--plugin-path".into(),
            "a".into(),
            "--output".into(),
            "o".into(),
            "tool".into(),
            "--output".into(),
            "--plugin-path".into(),
        ])
        .unwrap();
        assert_eq!(options.name.as_deref(), Some("tool"));
        assert_eq!(options.arguments, vec!["--output", "--plugin-path"]);
        assert!(parse(&["--output".into(), "o".into()]).is_err());
        assert!(parse(&["--list-plugins".into(), "x".into()]).is_err());
        assert!(parse(&["--timeout-ms".into(), "0".into(), "x".into()]).is_err());
        // A slot-wait limit of 0 is meaningful: every wait counts.
        let counted = parse(&["--slot-wait-limit-ms".into(), "0".into(), "x".into()]).unwrap();
        assert_eq!(counted.slot_wait_limit, Some(0));
        assert!(parse(&["--slot-wait-limit-ms".into(), "-1".into(), "x".into()]).is_err());
        // The overall wall bound is positive and given once.
        let bounded = parse(&["--wall-limit-ms".into(), "9".into(), "x".into()]).unwrap();
        assert_eq!(bounded.wall_limit, Some(9));
        assert!(parse(&["--wall-limit-ms".into(), "0".into(), "x".into()]).is_err());
        assert!(
            parse(&[
                "--wall-limit-ms".into(),
                "1".into(),
                "--wall-limit-ms".into(),
                "2".into(),
                "x".into()
            ])
            .is_err()
        );
        assert!(parse(&["--bogus".into(), "x".into()]).is_err());
    }

    #[test]
    fn path_is_never_searched() {
        let directories = search_path(&[], None, Path::new("/"));
        assert!(directories.is_empty());
        assert_eq!(find("ls", &directories), None);
    }

    fn claim(verdict: ProposedVerdict, certificates: usize) -> VerdictClaim {
        VerdictClaim {
            artifact: "a.c".into(),
            property: "p".into(),
            semantic_profile: "s".into(),
            scope: "x".into(),
            bounds: "b".into(),
            assumptions: BTreeMap::new(),
            evidence_version: 1,
            verdict,
            reason: "r".into(),
            certificates: (0..certificates)
                .map(|index| quirin_audit_plugin::CertificateReference {
                    kind: "k".into(),
                    path: format!("c{index}"),
                    sha256: "0".repeat(64),
                })
                .collect(),
        }
    }

    #[test]
    fn no_claim_is_certified_on_the_command_line() {
        use qcore_schemas::verdict::Verdict;
        for (verdict, expected) in [
            (ProposedVerdict::Safe, Verdict::Pending),
            (ProposedVerdict::Unsafe, Verdict::Pending),
            (ProposedVerdict::Unknown, Verdict::Unknown),
        ] {
            for certificates in [0, 1] {
                let classified = classify_claim(&claim(verdict, certificates));
                assert_eq!(classified.verdict("p").verdict(), expected);
            }
        }
    }

    #[test]
    fn the_join_never_lowers_a_host_verdict() {
        use qcore_schemas::verdict::Verdict;
        let host = BTreeMap::from([
            ("safe.c".to_owned(), ReasonedVerdict::safe()),
            (
                "bad.c".to_owned(),
                ReasonedVerdict::violation("leak", "a leak"),
            ),
        ]);
        let failed = PluginClaim::Failure {
            code: "plugin-timeout".into(),
            reason: "slow".into(),
        }
        .verdict("p");
        let (rows, aggregate) = join(&host, &failed, &[]);
        assert_eq!(rows["safe.c"].verdict(), Verdict::Unknown);
        assert_eq!(rows["bad.c"].verdict(), Verdict::Unsafe);
        assert_eq!(aggregate.unwrap().verdict(), Verdict::Unsafe);
        let pending = classify_claim(&claim(ProposedVerdict::Safe, 0)).verdict("p");
        let claims = vec![
            ("bad.c".to_owned(), pending.clone()),
            ("safe.c".to_owned(), pending),
        ];
        let (rows, _) = join(&host, &ReasonedVerdict::safe(), &claims);
        assert_eq!(rows["bad.c"].verdict(), Verdict::Unsafe);
        assert_eq!(rows["safe.c"].verdict(), Verdict::Pending);
        let (rows, aggregate) = join(&BTreeMap::new(), &ReasonedVerdict::safe(), &[]);
        assert!(rows.is_empty());
        assert!(aggregate.is_none());
        let failed = PluginClaim::Failure {
            code: "plugin-exit".into(),
            reason: "exit 3".into(),
        }
        .verdict("p");
        let (_, aggregate) = join(&BTreeMap::new(), &failed, &[]);
        assert_eq!(aggregate.unwrap().verdict(), Verdict::Unknown);
    }

    #[test]
    fn audit_report_rows_become_host_verdicts() {
        use qcore_schemas::verdict::Verdict;
        let report = json!({"units": [
            {"file": "a.c", "status": "Safe"},
            {"file": "b.c", "status": "Unsafe", "reason": "leak", "reason_code": "residual-custody"},
            {"file": "c.c", "status": "Pending", "reason_code": "awaiting-human-review"},
            {"file": "d.c", "status": "Pending", "reason_code": null},
            {"file": "e.c", "status": "data_only"},
            {"file": "f.c", "status": "gateway_failure"},
            {"file": "a.c", "status": "Unknown", "reason_code": "unsupported-syntax"},
        ]});
        let host = host_verdicts(&report).unwrap();
        assert_eq!(host["a.c"].verdict(), Verdict::Unknown);
        assert_eq!(host["b.c"].verdict(), Verdict::Unsafe);
        assert_eq!(host["c.c"].verdict(), Verdict::Pending);
        assert_eq!(host["d.c"].verdict(), Verdict::Unknown);
        assert!(!host.contains_key("e.c"));
        assert_eq!(host["f.c"].verdict(), Verdict::Unknown);
        assert!(host_verdicts(&json!({"units": [{"file": "x", "status": "Maybe"}]})).is_err());
        assert!(host_verdicts(&json!({})).is_err());
    }

    #[test]
    fn host_report_trust_distinguishes_bound_unbound_and_tampered() {
        use qcore_schemas::verdict::Verdict;
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("qcore-host-report-trust-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let report_path = dir.join("audit.json");
        let body = json!({"units": [{"file": "a.c", "status": "Safe"}]}).to_string();
        fs::write(&report_path, &body).unwrap();
        let bytes = body.as_bytes();
        let doc: Value = serde_json::from_slice(bytes).unwrap();
        let base_host = host_verdicts(&doc).unwrap();
        assert_eq!(base_host["a.c"].verdict(), Verdict::Safe);

        // 1. Unbound (no sibling invocation.json, no checkpoint) -> Unknown.
        let unbound = verify_host_report_trust(&report_path, bytes, &doc, &[]);
        assert!(matches!(unbound, HostReportTrust::Unbound { .. }));
        let downgraded = apply_host_report_trust(base_host.clone(), &unbound);
        assert_eq!(downgraded["a.c"].verdict(), Verdict::Unknown);

        // 2. Bound by matching sibling invocation.json -> Safe preserved.
        let inv_path = report_path.with_extension("invocation.json");
        fs::write(
            &inv_path,
            json!({"report_sha256": sha256_hex(bytes)}).to_string(),
        )
        .unwrap();
        let bound = verify_host_report_trust(&report_path, bytes, &doc, &[]);
        assert!(matches!(bound, HostReportTrust::BoundByInvocation { .. }));
        let preserved = apply_host_report_trust(base_host.clone(), &bound);
        assert_eq!(preserved["a.c"].verdict(), Verdict::Safe);

        // 3. Tampered (invocation.json digest disagrees) -> Unknown.
        fs::write(
            &inv_path,
            json!({"report_sha256": "0".repeat(64)}).to_string(),
        )
        .unwrap();
        let tampered = verify_host_report_trust(&report_path, bytes, &doc, &[]);
        assert!(matches!(tampered, HostReportTrust::Tampered { .. }));
        let rejected = apply_host_report_trust(base_host, &tampered);
        assert_eq!(rejected["a.c"].verdict(), Verdict::Unknown);

        let _ = fs::remove_dir_all(&dir);
    }

    /// Card FQ-63: a `.qo` checkpoint holding `rows`, written to `path`, read
    /// back as a verified checkpoint the way `prepare` reads `--qo`.
    fn verified_checkpoint(path: &Path, rows: &[Value]) -> VerifiedCheckpointRows {
        use crate::checkpoint::{CheckpointReader, RowStepSection, split_row};
        let mut checkpoint = crate::checkpoint::tests::sample();
        let (mut preparation, mut lowering, mut verdicts) = (
            RowStepSection::default(),
            RowStepSection::default(),
            RowStepSection::default(),
        );
        for row in rows {
            let [p, l, v] = split_row(row).unwrap();
            preparation.units.push(p);
            lowering.units.push(l);
            verdicts.units.push(v);
        }
        checkpoint.preparation = preparation;
        checkpoint.lowering = lowering;
        checkpoint.verdicts = verdicts;
        fs::write(path, checkpoint.to_bytes().unwrap()).unwrap();
        let mut reader = CheckpointReader::open(path).unwrap();
        reader.verify().unwrap();
        VerifiedCheckpointRows {
            sha256: reader.content_sha256().unwrap(),
            rows: checkpoint_unit_rows(&mut reader).unwrap(),
        }
    }

    /// Card FQ-63 controls: an invocation record without a digest or one
    /// that is malformed, and checkpoints that record every row, contradict a
    /// row or miss one. Only a binding record keeps a host `Safe`.
    #[test]
    fn host_report_trust_binds_by_invocation_digest_or_checkpoint_rows() {
        use qcore_schemas::verdict::Verdict;
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("qcore-host-report-binding-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let recorded = json!({
            "library": "lib", "file": "a.c", "status": "Safe", "reason": null,
            "reason_code": null, "source_functions": ["f"], "not_projected": [],
            "functions": [{"function": "f", "status": "Safe", "diagnostics": []}],
            "diagnostic_counts": {}, "ratio": 0.5,
        });
        let report_path = dir.join("audit.json");
        let write_report = |units: Value| {
            let body = serde_json::to_vec_pretty(&json!({"units": units})).unwrap();
            fs::write(&report_path, &body).unwrap();
            let document: Value = serde_json::from_slice(&body).unwrap();
            (body, document)
        };
        let invocation_path = report_path.with_extension("invocation.json");
        let verdict_of = |trust: &HostReportTrust, document: &Value| {
            apply_host_report_trust(host_verdicts(document).unwrap(), trust)["a.c"].verdict()
        };

        // The rows `.qo` composition writes are the rows the checkpoint reads back.
        let checkpoint = verified_checkpoint(&dir.join("a.qo"), std::slice::from_ref(&recorded));
        assert_eq!(checkpoint.rows, vec![recorded.clone()]);

        // Bound by checkpoint: every row recorded, no invocation record.
        let (body, document) = write_report(json!([recorded.clone()]));
        let trust = verify_host_report_trust(
            &report_path,
            &body,
            &document,
            std::slice::from_ref(&checkpoint),
        );
        assert_eq!(
            trust,
            HostReportTrust::BoundByCheckpoint {
                checkpoints_sha256: vec![checkpoint.sha256.clone()]
            }
        );
        assert_eq!(verdict_of(&trust, &document), Verdict::Safe);

        // Tampered: the checkpoint records `a.c` Unknown, the report says Safe.
        let mut honest = recorded.clone();
        honest["status"] = json!("Unknown");
        let honest_checkpoint =
            verified_checkpoint(&dir.join("b.qo"), std::slice::from_ref(&honest));
        let trust = verify_host_report_trust(
            &report_path,
            &body,
            &document,
            std::slice::from_ref(&honest_checkpoint),
        );
        assert!(
            matches!(&trust, HostReportTrust::Tampered { reason } if reason.contains("a.c")),
            "{trust:?}"
        );
        assert_eq!(verdict_of(&trust, &document), Verdict::Unknown);

        // A matching invocation digest does not outvote a contradicting checkpoint.
        fs::write(
            &invocation_path,
            json!({"report_sha256": sha256_hex(&body)}).to_string(),
        )
        .unwrap();
        let trust = verify_host_report_trust(
            &report_path,
            &body,
            &document,
            std::slice::from_ref(&honest_checkpoint),
        );
        assert!(
            matches!(trust, HostReportTrust::Tampered { .. }),
            "{trust:?}"
        );
        fs::remove_file(&invocation_path).unwrap();

        // Unbound: a checkpoint of other files records no row of this report.
        let mut other = recorded.clone();
        other["file"] = json!("z.c");
        let other_checkpoint = verified_checkpoint(&dir.join("c.qo"), std::slice::from_ref(&other));
        let trust = verify_host_report_trust(
            &report_path,
            &body,
            &document,
            std::slice::from_ref(&other_checkpoint),
        );
        assert!(
            matches!(trust, HostReportTrust::Unbound { .. }),
            "{trust:?}"
        );
        assert_eq!(verdict_of(&trust, &document), Verdict::Unknown);

        // Unbound: an invocation record written before FQ-63 carries no digest.
        fs::write(
            &invocation_path,
            json!({"tool": "quirin-audit"}).to_string(),
        )
        .unwrap();
        let trust = verify_host_report_trust(&report_path, &body, &document, &[]);
        assert!(
            matches!(&trust, HostReportTrust::Unbound { reason } if reason.contains("report_sha256")),
            "{trust:?}"
        );
        assert_eq!(verdict_of(&trust, &document), Verdict::Unknown);

        // Tampered: a malformed invocation record.
        fs::write(&invocation_path, b"[1, 2").unwrap();
        let trust = verify_host_report_trust(&report_path, &body, &document, &[]);
        assert!(
            matches!(trust, HostReportTrust::Tampered { .. }),
            "{trust:?}"
        );
        assert_eq!(verdict_of(&trust, &document), Verdict::Unknown);

        let _ = fs::remove_dir_all(&dir);
    }

    /// Card FQ-63: `write_invocation` binds the report it sits beside, and
    /// keeps a digest its caller already named.
    #[test]
    fn written_invocation_records_bind_their_report() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("qcore-invocation-binding-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let report = dir.join("report.json");
        let body = br#"{"units": [{"file": "a.c", "status": "Safe"}]}"#;
        fs::write(&report, body).unwrap();
        crate::current_route::write_invocation(&report, &json!({"tool": "quirin-audit"})).unwrap();
        let document: Value = serde_json::from_slice(body).unwrap();
        let read = || -> Value {
            serde_json::from_slice(&fs::read(report.with_extension("invocation.json")).unwrap())
                .unwrap()
        };
        assert_eq!(read()["report_sha256"], sha256_hex(body));
        assert!(verify_host_report_trust(&report, body, &document, &[]).is_bound());
        crate::current_route::write_invocation(
            &report,
            &json!({"tool": "quirin-audit x", "report_sha256": "named"}),
        )
        .unwrap();
        assert_eq!(read()["report_sha256"], "named");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Single-source decision-vector binding for
    /// `QCore.SubcommandCertificateRoute.classifyHostTrust` (card FQ-63,
    /// `tests/vectors/subcommand_host_report_trust.vectors.json`).
    #[test]
    fn host_report_trust_decision_vectors_hold() {
        let vf = crate::linker_parity::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/subcommand_host_report_trust.vectors.json"
        ));
        let mut harness = vf.harness();
        harness.assert_table(
            "classify_host_trust",
            |row| {
                let invocation = match row.str("invocation") {
                    "absent" => InvocationEvidence::Absent,
                    "unusable" => InvocationEvidence::Unusable,
                    "noDigest" => InvocationEvidence::NoDigest,
                    "digestMatches" => InvocationEvidence::DigestMatches,
                    "digestDiffers" => InvocationEvidence::DigestDiffers,
                    other => panic!("unknown InvocationEvidence `{other}`"),
                };
                let checkpoints = match row.str("checkpoints") {
                    "noCheckpoints" => CheckpointEvidence::NoCheckpoints,
                    "allRowsRecorded" => CheckpointEvidence::AllRowsRecorded,
                    "someRowUnrecorded" => CheckpointEvidence::SomeRowUnrecorded,
                    "someRowContradicted" => CheckpointEvidence::SomeRowContradicted,
                    other => panic!("unknown CheckpointEvidence `{other}`"),
                };
                match classify_host_report_trust(invocation, checkpoints) {
                    HostTrustClass::BoundByInvocation => "boundByInvocation",
                    HostTrustClass::BoundByCheckpoint => "boundByCheckpoint",
                    HostTrustClass::Unbound => "unbound",
                    HostTrustClass::Tampered => "tampered",
                }
            },
            |row| row.expected_str(),
        );
        harness.finish();
    }

    #[test]
    fn subcommand_records_need_independent_replay_and_reject_unbound_or_refuted() {
        use qcore_schemas::verdict::Verdict;
        use quirin_audit_plugin::CertificateReference;
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!(
                "qcore-subcommand-cert-route-{}",
                std::process::id()
            ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let plugin_sha = "a".repeat(64);
        let request_sha = "b".repeat(64);
        let checkers: [&dyn SubcommandCertificateChecker; 1] = [&QuirinCheckRecordChecker];

        let write_cert = |name: &str, payload: Value| -> (VerdictClaim, Vec<VerifiedArtifact>) {
            let path = dir.join(name);
            let bytes = serde_json::to_vec(&payload).unwrap();
            let sha = sha256_hex(&bytes);
            fs::write(&path, &bytes).unwrap();
            let path_str = path.display().to_string();
            let c = VerdictClaim {
                artifact: "unit.c".into(),
                property: "custody".into(),
                semantic_profile: "c11-custody".into(),
                scope: "unit".into(),
                bounds: "single-path".into(),
                assumptions: BTreeMap::new(),
                evidence_version: 2,
                verdict: ProposedVerdict::Safe,
                reason: "checked".into(),
                certificates: vec![CertificateReference {
                    kind: "check-record".into(),
                    path: name.to_owned(),
                    sha256: sha.clone(),
                }],
            };
            let artifacts = vec![VerifiedArtifact {
                path: path_str,
                relative: name.to_owned(),
                sha256: sha,
                bytes: bytes.len() as u64,
                kind: "check-record".into(),
            }];
            (c, artifacts)
        };

        // 1. A bound record can be produced without checking the artifact.
        let (c, artifacts) = write_cert(
            "valid.json",
            json!({
                "schema": QuirinCheckRecordChecker::SCHEMA,
                "plugin_sha256": plugin_sha,
                "request_sha256": request_sha,
                "artifact": "unit.c",
                "status": "Safe",
                "obligations_discharged": ["unit.c::custody"],
            }),
        );
        let classified = classify_claim_with_checkers(
            &c,
            &artifacts,
            "demo",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        assert_eq!(classified.code(), Some("QP016"));
        assert_eq!(classified.verdict("demo").verdict(), Verdict::Pending);
        let mut wrong = c.clone();
        wrong.artifact = "other.c".into();
        for (claim, request) in [(&wrong, request_sha.as_str()), (&c, "stale")] {
            let refused = classify_claim_with_checkers(
                claim,
                &artifacts,
                "demo",
                &plugin_sha,
                request,
                &checkers,
            );
            assert_eq!(refused.code(), Some("QP009"));
            assert_eq!(refused.verdict("demo").verdict(), Verdict::Unknown);
        }

        // 2. Unbound plugin SHA-256 -> Failure (QP009) -> Unknown.
        let (c, artifacts) = write_cert(
            "wrong-plugin.json",
            json!({
                "schema": QuirinCheckRecordChecker::SCHEMA,
                "plugin_sha256": "c".repeat(64),
                "request_sha256": request_sha,
                "artifact": "unit.c",
                "status": "Safe",
                "obligations_discharged": ["unit.c::custody"],
            }),
        );
        let classified = classify_claim_with_checkers(
            &c,
            &artifacts,
            "demo",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        assert_eq!(classified.code(), Some("QP009"));
        assert_eq!(classified.verdict("demo").verdict(), Verdict::Unknown);

        // 3. Refuted (incomplete obligations) -> Failure (QP009) -> Unknown.
        let (c, artifacts) = write_cert(
            "incomplete.json",
            json!({
                "schema": QuirinCheckRecordChecker::SCHEMA,
                "plugin_sha256": plugin_sha,
                "request_sha256": request_sha,
                "artifact": "unit.c",
                "status": "Safe",
                "obligations_discharged": [],
            }),
        );
        let classified = classify_claim_with_checkers(
            &c,
            &artifacts,
            "demo",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        assert_eq!(classified.code(), Some("QP009"));
        assert_eq!(classified.verdict("demo").verdict(), Verdict::Unknown);

        // 4. Unrecognized schema -> UncertifiedSafe (QP016) -> Pending.
        let (c, artifacts) = write_cert(
            "other-schema.json",
            json!({
                "schema": "other-plugin-record/1",
                "status": "Safe",
            }),
        );
        let classified = classify_claim_with_checkers(
            &c,
            &artifacts,
            "demo",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        assert_eq!(classified.code(), Some("QP016"));
        assert_eq!(classified.verdict("demo").verdict(), Verdict::Pending);

        // 5. Missing artifact for a known checker kind -> Failure (QP009) -> Unknown.
        let missing_known = VerdictClaim {
            certificates: vec![CertificateReference {
                kind: QuirinCheckRecordChecker::SCHEMA.into(),
                path: "missing.json".into(),
                sha256: "0".repeat(64),
            }],
            ..c.clone()
        };
        let classified = classify_claim_with_checkers(
            &missing_known,
            &[],
            "demo",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        assert_eq!(classified.code(), Some("QP009"));
        assert_eq!(classified.verdict("demo").verdict(), Verdict::Unknown);

        // 6. Missing artifact for an unknown certificate kind -> UncertifiedSafe (QP016) -> Pending.
        let missing_unknown = VerdictClaim {
            certificates: vec![CertificateReference {
                kind: "witness".into(),
                path: "w".into(),
                sha256: "0".repeat(64),
            }],
            ..c
        };
        let classified = classify_claim_with_checkers(
            &missing_unknown,
            &[],
            "demo",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        assert_eq!(classified.code(), Some("QP016"));
        assert_eq!(classified.verdict("demo").verdict(), Verdict::Pending);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn c11_custody_replay_admits_valid_matching_certificate() {
        use qcore_schemas::verdict::Verdict;
        use quirin_audit_plugin::CertificateReference;

        let dir =
            std::env::temp_dir().join(format!("qcore-c11-replay-admit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let plugin_sha = "1".repeat(64);
        let request_sha = "2".repeat(64);
        let artifact = "pool.c::acme_pool_put";
        let source_c11 = "void acme_pool_put(void *item) { (void)item; }";
        let pinned = PinnedC11Source::new("acme_pool_put", source_c11);
        let source_sha = pinned.source_sha256.clone();

        let replay_checker =
            QuirinC11CustodyReplayChecker::new().with_pinned_source(artifact, pinned);
        let checkers: [&dyn SubcommandCertificateChecker; 2] =
            [&QuirinCheckRecordChecker, &replay_checker];

        let cert = QuirinC11CustodyCertificate {
            schema: QuirinC11CustodyReplayChecker::SCHEMA.into(),
            plugin_sha256: plugin_sha.clone(),
            request_sha256: request_sha.clone(),
            artifact: artifact.into(),
            function: "acme_pool_put".into(),
            source_sha256: source_sha,
            status: "Safe".into(),
            parameters: vec![ResourceParameterMode::Borrowed],
            result: ResourceReturnMode::None,
            obligations_discharged: BTreeSet::from([format!("{artifact}::custody")]),
        };
        let bytes = serde_json::to_vec(&cert).unwrap();
        let cert_sha = sha256_hex(&bytes);
        let path = dir.join("custody-cert.json");
        fs::write(&path, &bytes).unwrap();

        let claim = VerdictClaim {
            artifact: artifact.into(),
            property: "custody".into(),
            semantic_profile: "c11-custody".into(),
            scope: "unit".into(),
            bounds: "single-path".into(),
            assumptions: BTreeMap::new(),
            evidence_version: 2,
            verdict: ProposedVerdict::Safe,
            reason: "replayed".into(),
            certificates: vec![CertificateReference {
                kind: QuirinC11CustodyReplayChecker::SCHEMA.into(),
                path: "custody-cert.json".into(),
                sha256: cert_sha.clone(),
            }],
        };
        let artifacts = vec![VerifiedArtifact {
            path: path.display().to_string(),
            relative: "custody-cert.json".into(),
            sha256: cert_sha,
            bytes: bytes.len() as u64,
            kind: QuirinC11CustodyReplayChecker::SCHEMA.into(),
        }];

        let classified = classify_claim_with_checkers(
            &claim,
            &artifacts,
            "pool-checker",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        match &classified {
            PluginClaim::CertifiedSafe(core_cert) => {
                assert_eq!(
                    core_cert.capability(),
                    VerifierCapability::ResourceContracts
                );
                assert_eq!(core_cert.unit().translation_unit, artifact);
            }
            other => panic!("expected CertifiedSafe, got {other:?}"),
        }
        assert_eq!(classified.code(), None);
        assert_eq!(classified.verdict("pool-checker").verdict(), Verdict::Safe);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn c11_custody_replay_keeps_missing_and_unrecognized_certificates_pending() {
        use qcore_schemas::verdict::Verdict;
        use quirin_audit_plugin::CertificateReference;

        let dir =
            std::env::temp_dir().join(format!("qcore-c11-replay-pending-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let plugin_sha = "3".repeat(64);
        let request_sha = "4".repeat(64);
        let artifact = "pool.c::acme_pool_put";
        let pinned = PinnedC11Source::new(
            "acme_pool_put",
            "void acme_pool_put(void *item) { (void)item; }",
        );
        let replay_checker =
            QuirinC11CustodyReplayChecker::new().with_pinned_source(artifact, pinned);
        let checkers: [&dyn SubcommandCertificateChecker; 2] =
            [&QuirinCheckRecordChecker, &replay_checker];

        // 1. Missing certificate -> QP008 -> Pending.
        let bare = VerdictClaim {
            artifact: artifact.into(),
            property: "custody".into(),
            semantic_profile: "c11-custody".into(),
            scope: "unit".into(),
            bounds: "single-path".into(),
            assumptions: BTreeMap::new(),
            evidence_version: 2,
            verdict: ProposedVerdict::Safe,
            reason: "claimed".into(),
            certificates: Vec::new(),
        };
        let classified = classify_claim_with_checkers(
            &bare,
            &[],
            "pool-checker",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        assert_eq!(classified.code(), Some("QP008"));
        assert_eq!(
            classified.verdict("pool-checker").verdict(),
            Verdict::Pending
        );

        // 2. Non-replaying check record -> QP016 -> Pending.
        let record_bytes = serde_json::to_vec(&json!({
            "schema": QuirinCheckRecordChecker::SCHEMA,
            "plugin_sha256": plugin_sha,
            "request_sha256": request_sha,
            "artifact": artifact,
            "status": "Safe",
            "obligations_discharged": [format!("{artifact}::custody")],
        }))
        .unwrap();
        let record_sha = sha256_hex(&record_bytes);
        let record_path = dir.join("record.json");
        fs::write(&record_path, &record_bytes).unwrap();
        let record_claim = VerdictClaim {
            certificates: vec![CertificateReference {
                kind: QuirinCheckRecordChecker::SCHEMA.into(),
                path: "record.json".into(),
                sha256: record_sha.clone(),
            }],
            ..bare.clone()
        };
        let record_artifacts = vec![VerifiedArtifact {
            path: record_path.display().to_string(),
            relative: "record.json".into(),
            sha256: record_sha,
            bytes: record_bytes.len() as u64,
            kind: QuirinCheckRecordChecker::SCHEMA.into(),
        }];
        let classified = classify_claim_with_checkers(
            &record_claim,
            &record_artifacts,
            "pool-checker",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        assert_eq!(classified.code(), Some("QP016"));
        assert_eq!(
            classified.verdict("pool-checker").verdict(),
            Verdict::Pending
        );

        // 3. Unrecognized schema -> QP016 -> Pending.
        let unknown_bytes = serde_json::to_vec(&json!({
            "schema": "unrecognized-cert/1",
            "status": "Safe",
        }))
        .unwrap();
        let unknown_sha = sha256_hex(&unknown_bytes);
        let unknown_path = dir.join("unknown.json");
        fs::write(&unknown_path, &unknown_bytes).unwrap();
        let unknown_claim = VerdictClaim {
            certificates: vec![CertificateReference {
                kind: "unrecognized-cert/1".into(),
                path: "unknown.json".into(),
                sha256: unknown_sha.clone(),
            }],
            ..bare
        };
        let unknown_artifacts = vec![VerifiedArtifact {
            path: unknown_path.display().to_string(),
            relative: "unknown.json".into(),
            sha256: unknown_sha,
            bytes: unknown_bytes.len() as u64,
            kind: "unrecognized-cert/1".into(),
        }];
        let classified = classify_claim_with_checkers(
            &unknown_claim,
            &unknown_artifacts,
            "pool-checker",
            &plugin_sha,
            &request_sha,
            &checkers,
        );
        assert_eq!(classified.code(), Some("QP016"));
        assert_eq!(
            classified.verdict("pool-checker").verdict(),
            Verdict::Pending
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn c11_custody_replay_rejects_tampered_mismatched_and_unsafe_claims_fail_closed() {
        use qcore_schemas::verdict::Verdict;
        use quirin_audit_plugin::CertificateReference;

        let dir =
            std::env::temp_dir().join(format!("qcore-c11-replay-reject-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let plugin_sha = "5".repeat(64);
        let request_sha = "6".repeat(64);
        let artifact = "pool.c::acme_pool_put";
        let source_c11 = "void acme_pool_put(void *item) { (void)item; }";
        let pinned = PinnedC11Source::new("acme_pool_put", source_c11);
        let source_sha = pinned.source_sha256.clone();

        let replay_checker =
            QuirinC11CustodyReplayChecker::new().with_pinned_source(artifact, pinned);
        let checkers: [&dyn SubcommandCertificateChecker; 2] =
            [&QuirinCheckRecordChecker, &replay_checker];

        let base_cert = QuirinC11CustodyCertificate {
            schema: QuirinC11CustodyReplayChecker::SCHEMA.into(),
            plugin_sha256: plugin_sha.clone(),
            request_sha256: request_sha.clone(),
            artifact: artifact.into(),
            function: "acme_pool_put".into(),
            source_sha256: source_sha,
            status: "Safe".into(),
            parameters: vec![ResourceParameterMode::Borrowed],
            result: ResourceReturnMode::None,
            obligations_discharged: BTreeSet::from([format!("{artifact}::custody")]),
        };

        let check_rejected =
            |label: &str,
             cert: &QuirinC11CustodyCertificate,
             active_checkers: &[&dyn SubcommandCertificateChecker]| {
                let bytes = serde_json::to_vec(cert).unwrap();
                let cert_sha = sha256_hex(&bytes);
                let name = format!("{label}.json");
                let path = dir.join(&name);
                fs::write(&path, &bytes).unwrap();
                let claim = VerdictClaim {
                    artifact: cert.artifact.clone(),
                    property: "custody".into(),
                    semantic_profile: "c11-custody".into(),
                    scope: "unit".into(),
                    bounds: "single-path".into(),
                    assumptions: BTreeMap::new(),
                    evidence_version: 2,
                    verdict: ProposedVerdict::Safe,
                    reason: "claimed".into(),
                    certificates: vec![CertificateReference {
                        kind: QuirinC11CustodyReplayChecker::SCHEMA.into(),
                        path: name.clone(),
                        sha256: cert_sha.clone(),
                    }],
                };
                let artifacts = vec![VerifiedArtifact {
                    path: path.display().to_string(),
                    relative: name,
                    sha256: cert_sha,
                    bytes: bytes.len() as u64,
                    kind: QuirinC11CustodyReplayChecker::SCHEMA.into(),
                }];
                let classified = classify_claim_with_checkers(
                    &claim,
                    &artifacts,
                    "pool-checker",
                    &plugin_sha,
                    &request_sha,
                    active_checkers,
                );
                assert_eq!(
                    classified.code(),
                    Some("QP009"),
                    "{label}: expected QP009, got {classified:?}"
                );
                assert_eq!(
                    classified.verdict("pool-checker").verdict(),
                    Verdict::Unknown,
                    "{label}: expected Unknown"
                );
            };

        // 1. Tampered source_sha256.
        let mut tampered_source = base_cert.clone();
        tampered_source.source_sha256 = "f".repeat(64);
        check_rejected("tampered-source-sha", &tampered_source, &checkers);

        // 2. Tampered plugin_sha256.
        let mut tampered_plugin = base_cert.clone();
        tampered_plugin.plugin_sha256 = "e".repeat(64);
        check_rejected("tampered-plugin-sha", &tampered_plugin, &checkers);

        // 3. Stale/mismatched request_sha256.
        let mut stale_request = base_cert.clone();
        stale_request.request_sha256 = "d".repeat(64);
        check_rejected("stale-request-sha", &stale_request, &checkers);

        // 4. Mismatched function identity.
        let mut wrong_function = base_cert.clone();
        wrong_function.function = "other_fn".into();
        check_rejected("wrong-function", &wrong_function, &checkers);

        // 5. Lying about claimed resource modes (claims Released, core infers Borrowed).
        let mut wrong_modes = base_cert.clone();
        wrong_modes.parameters = vec![ResourceParameterMode::Released { nullable: false }];
        check_rejected("wrong-modes", &wrong_modes, &checkers);

        // 6. Unpinned artifact (default empty replay checker).
        let empty_replay = QuirinC11CustodyReplayChecker::default();
        let empty_checkers: [&dyn SubcommandCertificateChecker; 2] =
            [&QuirinCheckRecordChecker, &empty_replay];
        check_rejected("unpinned-artifact", &base_cert, &empty_checkers);

        // 7. Unsafe / uncontracted C11 body fails closed even when digest matches.
        let unsafe_artifact = "bad.c::bad_put";
        let unsafe_source = "extern void mystery(void *p); void bad_put(void *p) { mystery(p); }";
        let unsafe_pinned = PinnedC11Source::new("bad_put", unsafe_source);
        let unsafe_sha = unsafe_pinned.source_sha256.clone();
        let unsafe_replay =
            QuirinC11CustodyReplayChecker::new().with_pinned_source(unsafe_artifact, unsafe_pinned);
        let unsafe_checkers: [&dyn SubcommandCertificateChecker; 2] =
            [&QuirinCheckRecordChecker, &unsafe_replay];
        let unsafe_cert = QuirinC11CustodyCertificate {
            artifact: unsafe_artifact.into(),
            function: "bad_put".into(),
            source_sha256: unsafe_sha,
            obligations_discharged: BTreeSet::from([format!("{unsafe_artifact}::custody")]),
            ..base_cert
        };
        check_rejected("unsafe-c11-body", &unsafe_cert, &unsafe_checkers);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compose_audit_report_rows_joins_by_applied_contract_and_preserves_records() {
        use qcore_schemas::verdict::PendingReason;
        assert_eq!(
            claim_callee_symbol("openssl@3.0.15::SSL_CTX_new"),
            "SSL_CTX_new"
        );
        assert_eq!(
            claim_callee_symbol("libcurl:curl_easy_init"),
            "curl_easy_init"
        );
        assert_eq!(claim_callee_symbol("bare_fn"), "bare_fn");

        let report = json!({
            "units": [
                {
                    "file": "tls.c",
                    "status": "Safe",
                    "reason": "",
                    "reason_code": null,
                    "functions": [
                        {
                            "name": "init_tls",
                            "status": "Safe",
                            "contract_dependencies": { "declarations": ["SSL_CTX_new"] }
                        },
                        {
                            "name": "helper_only",
                            "status": "Safe",
                            "contract_dependencies": { "declarations": ["unrelated_fn"] }
                        }
                    ]
                },
                {
                    "file": "http.c",
                    "status": "Safe",
                    "reason": "",
                    "reason_code": null,
                    "functions": [
                        {
                            "name": "fetch_http",
                            "status": "Safe",
                            "contract_dependencies": { "declarations": ["curl_easy_init"] }
                        }
                    ]
                },
                {
                    "file": "bug.c",
                    "status": "Unsafe",
                    "reason": "a leak",
                    "reason_code": "residual-custody",
                    "functions": [
                        {
                            "name": "leaky_tls",
                            "status": "Unsafe",
                            "contract_dependencies": { "declarations": ["SSL_CTX_new"] }
                        }
                    ]
                }
            ]
        });
        let run_safe = Contribution {
            source: Source::new(SourceKind::Run, "quirin-audit-demo@1"),
            answer: None,
            verdict: ReasonedVerdict::safe(),
        };
        let claims = vec![
            BoundSubcommandClaim {
                artifact: "openssl@3.0.15::SSL_CTX_new".into(),
                property: "openssl-contract/constructor".into(),
                contribution: Contribution {
                    source: Source::new(SourceKind::Plugin, "quirin-audit-demo@1"),
                    answer: None,
                    verdict: ReasonedVerdict::safe(),
                },
            },
            BoundSubcommandClaim {
                artifact: "libcurl:curl_easy_init".into(),
                property: "libcurl-contract".into(),
                contribution: Contribution {
                    source: Source::new(SourceKind::Plugin, "quirin-audit-demo@1"),
                    answer: None,
                    verdict: ReasonedVerdict::pending(
                        PendingReason::PluginClaimUncertified,
                        "uncertified libcurl claim",
                    ),
                },
            },
        ];
        let bound_trust = HostReportTrust::BoundByInvocation {
            invocation_sha256: "a".repeat(64),
        };
        let composed = compose_audit_report_rows(
            &report,
            Some(&bound_trust),
            "quirin-audit-demo@1",
            &run_safe,
            &claims,
        );
        assert_eq!(composed["composed_units"], 3);
        assert_eq!(composed["composed_functions"], 3);
        assert_eq!(composed["counts"]["Safe"], 1);
        assert_eq!(composed["counts"]["Pending"], 1);
        assert_eq!(composed["counts"]["Unsafe"], 1);

        // tls.c: certified Safe keeps Safe, records host_status + plugin_links; helper_only untouched.
        let tls = &composed["units"][0];
        assert_eq!(tls["status"], "Safe");
        assert_eq!(tls["functions"][0]["status"], "Safe");
        assert_eq!(tls["functions"][0]["host_status"], "Safe");
        assert_eq!(
            tls["functions"][0]["plugin_links"][0]["callee"],
            "SSL_CTX_new"
        );
        assert!(tls["functions"][1].get("plugin_links").is_none());

        // http.c: uncertified Pending raises Safe -> Pending and preserves host_status / host_verdict.
        let http = &composed["units"][1];
        assert_eq!(http["status"], "Pending");
        assert_eq!(http["host_verdict"]["status"], "Safe");
        assert_eq!(http["functions"][0]["status"], "Pending");
        assert_eq!(http["functions"][0]["host_status"], "Safe");

        // bug.c: certified Safe never lowers Unsafe.
        let bug = &composed["units"][2];
        assert_eq!(bug["status"], "Unsafe");
        assert_eq!(bug["functions"][0]["status"], "Unsafe");

        // Unbound host report trust downgrades Safe -> Unknown even with certified Safe claims.
        let unbound_trust = HostReportTrust::Unbound {
            reason: "no invocation record".into(),
        };
        let downgraded = compose_audit_report_rows(
            &report,
            Some(&unbound_trust),
            "quirin-audit-demo@1",
            &run_safe,
            &claims,
        );
        assert_eq!(downgraded["units"][0]["status"], "Unknown");
        assert_eq!(downgraded["units"][0]["host_verdict"]["status"], "Safe");
        assert_eq!(downgraded["units"][1]["status"], "Unknown");
        assert_eq!(downgraded["units"][2]["status"], "Unsafe");
    }

    /// Single-source decision-vector binding for
    /// `QCore.SubcommandHostReportScope.classifyHostScope`
    /// (`SUBCOMMAND-HOST-REPORT-SCOPE`,
    /// `tests/vectors/subcommand_host_report_scope.vectors.json`).
    #[test]
    fn host_report_scope_decision_vectors_hold() {
        let vf = crate::linker_parity::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/subcommand_host_report_scope.vectors.json"
        ));
        let mut harness = vf.harness();
        harness.assert_table(
            "classify_host_scope",
            |row| {
                let coverage = match row.str("coverage") {
                    "whole" => CoverageEvidence::Whole,
                    "partialNamed" => CoverageEvidence::PartialNamed,
                    "partialUnnamed" => CoverageEvidence::PartialUnnamed,
                    other => panic!("unknown CoverageEvidence `{other}`"),
                };
                let compatibility = match row.str("compatibility") {
                    "compatible" => ScopeCompatibility::Compatible,
                    "mismatched" => ScopeCompatibility::Mismatched,
                    other => panic!("unknown ScopeCompatibility `{other}`"),
                };
                match classify_host_report_scope(coverage, compatibility) {
                    HostScopeClass::WholeCompatible => "wholeCompatible",
                    HostScopeClass::PartialScoped => "partialScoped",
                    HostScopeClass::FailClosedUnknown => "failClosedUnknown",
                }
            },
            |row| row.expected_str(),
        );
        harness.finish();
    }

    #[test]
    fn host_report_scope_preserves_verdict_tuple_and_whole_vs_partial_coverage() {
        use qcore_schemas::verdict::Verdict;
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("qcore-host-report-scope-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Whole report with explicit verdict tuple and sibling invocation assumptions.
        let whole_path = dir.join("whole.json");
        let whole_doc = json!({
            "schema_version": 1,
            "source_revision": "rev-1",
            "property": "resource-custody.v1",
            "semantic_profile": "c11-custody.v1",
            "scope": "whole configured target",
            "bounds": "single-path gateway budget",
            "assumptions": ["declared-libc-contracts"],
            "evidence_version": "qcore-audit-report.v1",
            "units": [
                {"library": "core", "file": "a.c", "status": "Safe"},
                {"library": "core", "file": "b.c", "status": "Safe"}
            ]
        });
        fs::write(&whole_path, serde_json::to_vec(&whole_doc).unwrap()).unwrap();
        fs::write(
            whole_path.with_extension("invocation.json"),
            serde_json::to_vec(&json!({
                "source_revision": "rev-1",
                "semantic_profile": "c11-custody.v1",
                "gateway_rules_off": ["rule-99"]
            }))
            .unwrap(),
        )
        .unwrap();
        let whole_scope =
            extract_host_report_scope(&whole_path, &whole_doc, &[], &AuditIdentity::default());
        assert_eq!(whole_scope.status, "whole");
        assert_eq!(whole_scope.scope_class(), HostScopeClass::WholeCompatible);
        assert_eq!(whole_scope.verdict_tuple.property, "resource-custody.v1");
        assert_eq!(whole_scope.verdict_tuple.semantic_profile, "c11-custody.v1");
        assert_eq!(whole_scope.verdict_tuple.scope, "whole configured target");
        assert_eq!(
            whole_scope.verdict_tuple.bounds,
            "single-path gateway budget"
        );
        assert_eq!(
            whole_scope.verdict_tuple.evidence_version,
            "qcore-audit-report.v1"
        );
        assert!(
            whole_scope
                .verdict_tuple
                .assumptions
                .contains("declared-libc-contracts")
        );
        assert!(
            whole_scope
                .verdict_tuple
                .assumptions
                .contains("gateway_rules_off=rule-99")
        );
        assert_eq!(whole_scope.unit_coverage.reported_units, 2);
        assert_eq!(whole_scope.aggregate_scope_json()["kind"], "whole");
        let whole_agg =
            apply_host_report_scope_to_aggregate(Some(ReasonedVerdict::safe()), Some(&whole_scope))
                .unwrap();
        assert_eq!(whole_agg.verdict(), Verdict::Safe);

        // 2. Named subset report via sibling invocation `selection`.
        let named_path = dir.join("named-subset.json");
        let named_doc = json!({
            "schema_version": 1,
            "source_revision": "rev-1",
            "semantic_profile": "c11-custody.v1",
            "scope": "generic resource projection",
            "units": [
                {"library": "core", "file": "a.c", "status": "Safe"}
            ]
        });
        fs::write(&named_path, serde_json::to_vec(&named_doc).unwrap()).unwrap();
        fs::write(
            named_path.with_extension("invocation.json"),
            serde_json::to_vec(&json!({
                "source_revision": "rev-1",
                "selection": {
                    "name": "tls-subset",
                    "groups": [{"library": "core", "files": ["a.c"]}]
                }
            }))
            .unwrap(),
        )
        .unwrap();
        let named_scope = extract_host_report_scope(
            &named_path,
            &named_doc,
            &[VerifiedCheckpointRows {
                sha256: "a".repeat(64),
                rows: vec![
                    json!({"library": "core", "file": "a.c", "status": "Safe"}),
                    json!({"library": "core", "file": "b.c", "status": "Safe"}),
                ],
            }],
            &AuditIdentity {
                revision: Some("rev-1".into()),
                ..AuditIdentity::default()
            },
        );
        assert_eq!(named_scope.status, "partial_scoped");
        assert_eq!(named_scope.scope_class(), HostScopeClass::PartialScoped);
        assert_eq!(named_scope.unit_coverage.reported_units, 1);
        assert_eq!(named_scope.unit_coverage.total_units, Some(2));
        assert_eq!(
            named_scope.unit_coverage.missing_checkpoint_files,
            vec!["b.c"]
        );
        assert_eq!(named_scope.aggregate_scope_json()["kind"], "partial");
        assert_eq!(
            named_scope.aggregate_scope_json()["scope_name"],
            "tls-subset"
        );
        assert!(
            named_scope
                .verdict_tuple
                .assumptions
                .contains("unit_selection=tls-subset")
        );
        let named_agg =
            apply_host_report_scope_to_aggregate(Some(ReasonedVerdict::safe()), Some(&named_scope))
                .unwrap();
        assert_eq!(named_agg.verdict(), Verdict::Safe);

        // 3. Unnamed partial report (omits checkpoint unit with no named selection) -> Unknown aggregate.
        let unnamed_path = dir.join("unnamed-subset.json");
        let unnamed_doc = json!({
            "schema_version": 1,
            "source_revision": "rev-1",
            "units": [
                {"library": "core", "file": "a.c", "status": "Safe"}
            ]
        });
        fs::write(&unnamed_path, serde_json::to_vec(&unnamed_doc).unwrap()).unwrap();
        let unnamed_scope = extract_host_report_scope(
            &unnamed_path,
            &unnamed_doc,
            &[VerifiedCheckpointRows {
                sha256: "b".repeat(64),
                rows: vec![
                    json!({"library": "core", "file": "a.c", "status": "Safe"}),
                    json!({"library": "core", "file": "b.c", "status": "Safe"}),
                ],
            }],
            &AuditIdentity {
                revision: Some("rev-1".into()),
                ..AuditIdentity::default()
            },
        );
        assert_eq!(unnamed_scope.status, "partial_unnamed");
        assert_eq!(
            unnamed_scope.scope_class(),
            HostScopeClass::FailClosedUnknown
        );
        assert_eq!(
            unnamed_scope.aggregate_scope_json()["kind"],
            "partial_unnamed"
        );
        let unnamed_agg = apply_host_report_scope_to_aggregate(
            Some(ReasonedVerdict::safe()),
            Some(&unnamed_scope),
        )
        .unwrap();
        assert_eq!(unnamed_agg.verdict(), Verdict::Unknown);
        assert!(
            unnamed_agg
                .reasons()
                .iter()
                .any(|reason| reason.detail.contains("host-report-scope-partial-unnamed"))
        );
        // Never lowers an existing Unsafe aggregate.
        let unsafe_agg = apply_host_report_scope_to_aggregate(
            Some(ReasonedVerdict::violation("leak", "a leak")),
            Some(&unnamed_scope),
        )
        .unwrap();
        assert_eq!(unsafe_agg.verdict(), Verdict::Unsafe);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn host_report_scope_fails_closed_on_mismatched_or_incompatible_scopes() {
        use qcore_schemas::verdict::Verdict;
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!(
                "qcore-host-report-scope-mismatch-{}",
                std::process::id()
            ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Report semantic_profile disagrees with sibling invocation semantic_profile.
        let path = dir.join("mismatch.json");
        let doc = json!({
            "schema_version": 1,
            "semantic_profile": "profile-a",
            "units": [
                {"library": "core", "file": "a.c", "status": "Safe"},
                {"library": "core", "file": "bad.c", "status": "Unsafe", "reason": "leak", "reason_code": "residual-custody"}
            ]
        });
        fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
        fs::write(
            path.with_extension("invocation.json"),
            serde_json::to_vec(&json!({"semantic_profile": "profile-b"})).unwrap(),
        )
        .unwrap();
        let scope = extract_host_report_scope(&path, &doc, &[], &AuditIdentity::default());
        assert_eq!(scope.status, "mismatch");
        assert_eq!(scope.compatibility(), ScopeCompatibility::Mismatched);
        assert_eq!(scope.scope_class(), HostScopeClass::FailClosedUnknown);
        let host = apply_host_report_scope_to_host(host_verdicts(&doc).unwrap(), &scope);
        assert_eq!(host["a.c"].verdict(), Verdict::Unknown);
        assert_eq!(host["bad.c"].verdict(), Verdict::Unsafe);
        let agg = apply_host_report_scope_to_aggregate(Some(ReasonedVerdict::safe()), Some(&scope))
            .unwrap();
        assert_eq!(agg.verdict(), Verdict::Unknown);

        // Composed audit rows also fail closed on scope mismatch.
        let run_safe = Contribution {
            source: Source::new(SourceKind::Run, "quirin-audit-demo@1"),
            answer: None,
            verdict: ReasonedVerdict::safe(),
        };
        let bound_trust = HostReportTrust::BoundByInvocation {
            invocation_sha256: "a".repeat(64),
        };
        let composed = compose_audit_report_rows_with_scope(
            &doc,
            Some(&bound_trust),
            Some(&scope),
            "quirin-audit-demo@1",
            &run_safe,
            &[],
        );
        assert_eq!(composed["units"][0]["status"], "Unknown");
        assert_eq!(composed["units"][1]["status"], "Unsafe");
        assert_eq!(composed["host_report_scope"]["status"], "mismatch");

        // 2. Claim semantic_profile disagrees with host report's explicit semantic_profile.
        let compat_path = dir.join("compat.json");
        let compat_doc = json!({
            "schema_version": 1,
            "semantic_profile": "c11-custody.v1",
            "units": [{"library": "core", "file": "a.c", "status": "Safe"}]
        });
        fs::write(&compat_path, serde_json::to_vec(&compat_doc).unwrap()).unwrap();
        let compat_scope =
            extract_host_report_scope(&compat_path, &compat_doc, &[], &AuditIdentity::default());
        assert_eq!(compat_scope.scope_class(), HostScopeClass::WholeCompatible);
        let host_map = host_verdicts(&compat_doc).unwrap();
        let mut wrong_profile_claim = claim(ProposedVerdict::Safe, 0);
        wrong_profile_claim.semantic_profile = "other-profile.v2".into();
        let safe_contrib = Contribution {
            source: Source::new(SourceKind::Plugin, "p"),
            answer: None,
            verdict: ReasonedVerdict::safe(),
        };
        let checked = apply_host_report_scope_to_claim(
            &wrong_profile_claim,
            safe_contrib,
            &host_map,
            Some(&compat_scope),
        );
        assert_eq!(checked.verdict.verdict(), Verdict::Unknown);
        assert!(
            checked
                .verdict
                .reasons()
                .iter()
                .any(|reason| reason.detail.contains("host-report-scope-mismatch"))
        );

        // 3. Report revision disagrees with verified checkpoint revision -> Mismatched.
        let rev_scope = extract_host_report_scope(
            &compat_path,
            &json!({
                "source_revision": "rev-1",
                "units": [{"library": "core", "file": "a.c", "status": "Safe"}]
            }),
            &[],
            &AuditIdentity {
                revision: Some("rev-2".into()),
                ..AuditIdentity::default()
            },
        );
        assert_eq!(rev_scope.status, "mismatch");
        assert_eq!(rev_scope.scope_class(), HostScopeClass::FailClosedUnknown);

        // 4. Impossible total_units < reported_units -> Mismatched.
        let bad_total_scope = extract_host_report_scope(
            &compat_path,
            &json!({
                "total_units": 1,
                "units": [
                    {"library": "core", "file": "a.c", "status": "Safe"},
                    {"library": "core", "file": "b.c", "status": "Safe"}
                ]
            }),
            &[],
            &AuditIdentity::default(),
        );
        assert_eq!(bad_total_scope.status, "mismatch");
        assert_eq!(
            bad_total_scope.scope_class(),
            HostScopeClass::FailClosedUnknown
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
