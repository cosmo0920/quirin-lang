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

//! The configured current-revision route (card **W44-QUIRIN-AUDIT-PROVIDERS**),
//! moved here from `compiler/examples/support/cycle19_compatibility.rs`
//! unchanged in behaviour: `quirin-audit current` runs it, and the compiler
//! example's configured route is a thin wrapper over it.
//!
//! Every selected compilation configuration of the profile's `audit.json`
//! library groups, then of an optional Monkey (forced-Libevent) database, is
//! one [`CurrentAudit`] task, analysed on up to `jobs` threads and folded in
//! selection order (card W44-AUDIT-PARALLEL-UNITS). Card
//! CURRENT-MONKEY-LINKED-CONFIGURATION: with `monkey_linked`, Monkey's units
//! come from the main compile database instead (the configuration linked into
//! `fluent-bit`, label `monkey`), and a Monkey database is only accounted
//! for: each of its units is replaced by the linked unit of the same file or
//! stays as a not-linked `Unknown` unit. Every database record must
//! name the configured Clang C driver (`/usr/bin/cc` and other substitutes
//! refuse before any unit is analysed). Historical source/native/provider
//! evidence is not admitted: its sidecar paths are overwritten with explicit
//! Unknown records so no older Checked evidence survives beside a new
//! inventory.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use qcore_contract::profile_loader::LoadedProfile;
use serde_json::Value;

use crate::compile_db::{
    CompileEntry, compile_entries, compiler_options_compatibility as compiler_options,
};
use crate::cross_unit_links::{DerivedResolution, LinkMap};
use crate::current::{CurrentAudit, EntryOutcome, distinct_configurations, select_configurations};
use crate::evidence::EvidenceMode;
use crate::parallel::run_ordered;
use crate::providers::ContractInput;
use crate::unit_selection::UnitSelection;

/// Everything the configured current-revision route reads and writes.
pub struct CurrentRoute<'a> {
    /// The checkout under audit; its `HEAD` is the audited revision.
    pub checkout: &'a Path,
    /// The source profile: library groups (`audit.json`), source roots, pins.
    pub profile: &'a LoadedProfile,
    /// The resource contracts: a manifest or a lowered provider selection.
    pub contracts: &'a ContractInput,
    /// Which evidence the run admits.
    pub mode: EvidenceMode,
    /// The main compilation database; `<checkout>/build/compile_commands.json`
    /// when absent.
    pub compile_database: Option<&'a Path>,
    /// The Monkey compilation database, whose units join as `monkey-libevent`.
    /// Under [`Self::monkey_linked`] it is only accounted for, never analysed.
    pub monkey_database: Option<&'a Path>,
    /// Card CURRENT-MONKEY-LINKED-CONFIGURATION: analyse Monkey's units as the
    /// main compile database configures them (the configuration linked into
    /// `fluent-bit`), under [`LINKED_MONKEY_LABEL`]. With
    /// [`Self::monkey_database`], each standalone unit is replaced by its
    /// linked counterpart (the same file) or, without one, stays in the
    /// denominator as a not-linked `Unknown` unit under its own key.
    pub monkey_linked: bool,
    /// Report paths. The diagnostic report also names its `.contracts.json`,
    /// `.chunk-contracts.json` and `.source-effects.json` siblings.
    pub monkey_source_report: Option<&'a Path>,
    pub diagnostic_report: Option<&'a Path>,
    pub binding_directory: Option<&'a Path>,
    /// The first console line's label (`<label> <revision> (current checkout)`).
    pub label: &'a str,
    /// The second console line, naming where historical evidence lives.
    pub historical_note: &'a str,
    /// The historical reference revision the Unknown sidecars name.
    pub historical_reference_revision: &'a str,
    /// Translation units analysed concurrently (already resolved).
    pub jobs: usize,
    /// Card W45-FB-SYSTEM-SELECTION: an explicit unit selection replacing the
    /// profile's `audit.json` groups, or `None` for the profile's own groups.
    pub selection: Option<&'a UnitSelection>,
    /// Optional per-library provider scoping table: each library slice is
    /// audited sequentially under its own provider selection plus its
    /// transitive `dependent_libraries` closure, dropping the slice's
    /// contract environment and unit outcomes before the next slice starts.
    pub library_providers: Option<&'a crate::providers::ResolvedLibraryProvidersTable>,
    /// Card W48-PLUGIN-VERDICT-PRESERVATION: the trusted-core checkers a
    /// library caller supplies for checker plugins; the command line supplies
    /// none (`PluginCheckers::default()`).
    pub plugin_checkers: crate::user_plugins::PluginCheckers<'a>,
    /// Enable the `c.parallel.race.v1` master-worker race checker explicitly
    /// (`--parallel-races`); also auto-enabled when any loaded contract module
    /// carries `#import std.contract.parallel;`.
    pub parallel_races: bool,
    /// Minimum `UnsafeSeverity` that blocks CI in the parallel-race pass
    /// (`--fail-on-severity`, default `Low` = all `Unsafe` block).
    pub parallel_fail_on_severity: qcore_c_gateway::parallel_race::UnsafeSeverity,
    /// Enable the `c.array.refinement.v1` array-bounds refinement audit pass
    /// (`--array-bounds`).
    pub array_bounds: bool,
    /// Optional external `quirin-bounds-provider-*` directories or crate names
    /// (`--bounds-provider NAME_OR_DIR`)
    /// loaded alongside caller contracts when `--array-bounds` or `#import std.contract.bounds;`
    /// is active.
    pub bounds_providers: &'a [PathBuf],
}

/// One configured-route compilation configuration, in selection order.
#[derive(Clone)]
pub(crate) struct ConfiguredTask<'a> {
    pub(crate) group: usize,
    pub(crate) library: &'a str,
    pub(crate) expected_source: Result<PathBuf, String>,
    pub(crate) input: TaskInput<'a>,
    pub(crate) unresolved: Option<&'a str>,
}

/// What a task analyses: a compilation record, or a selected file the
/// database has no record for (card W45-FB-SYSTEM-SELECTION), which stays in
/// the denominator as an `Unknown` unit.
#[derive(Clone, Copy)]
pub(crate) enum TaskInput<'a> {
    Configured(&'a CompileEntry),
    Absent(&'a str),
    /// Card CURRENT-MONKEY-LINKED-CONFIGURATION: a standalone Monkey unit the
    /// linked configuration does not compile (checkout-relative file, reason).
    NotLinked(&'a str, &'a str),
}

/// One selected group: its report label, its configured units in order (a
/// file without a record is `Absent` at its own position), and its refusal.
type Group<'a> = (String, Vec<Selected<'a>>, Option<&'static str>);

enum Selected<'a> {
    Configured(CompileEntry),
    Absent(&'a str),
    NotLinked { file: String, reason: String },
}

/// Card CURRENT-MONKEY-LINKED-CONFIGURATION: the report label (and unit key
/// prefix) of Monkey's units in the configuration linked into `fluent-bit`.
pub const LINKED_MONKEY_LABEL: &str = "monkey";
/// The label of the standalone, forced-Libevent Monkey configuration.
pub const STANDALONE_MONKEY_LABEL: &str = "monkey-libevent";

/// Card CURRENT-MONKEY-LINKED-CONFIGURATION: Monkey's units in the main
/// compile database, by the route's Monkey unit rule ([`is_monkey_unit`])
/// under `<checkout>/lib/monkey`: every distinct configuration, records
/// matched by located path and two spellings of one file refused. Empty when
/// the database compiles none; [`run_current_route`] refuses that, and the
/// link step reads it as no Monkey unit.
///
/// # Errors
/// An aliased spelling (`input-path-alias`).
pub fn linked_monkey_configurations(
    entries: &[CompileEntry],
    checkout: &Path,
) -> Result<Vec<CompileEntry>, String> {
    let root = checkout.join("lib/monkey");
    let selected = entries
        .iter()
        .filter(|entry| is_monkey_unit(&root, &entry.file))
        .collect::<Vec<_>>();
    crate::input_paths::refuse_aliases(selected.iter().copied())?;
    Ok(distinct_configurations(selected.into_iter().cloned()))
}

/// The checkout-relative file of a linked Monkey configuration.
fn checkout_relative(file: &Path, checkout: &Path) -> Result<String, String> {
    crate::input_paths::relative_within(file, checkout)
        .map(|relative| crate::repository_path(&relative))
        .ok_or_else(|| format!("Monkey source outside the checkout: {}", file.display()))
}

/// Card CURRENT-MONKEY-LINKED-CONFIGURATION: how a linked run accounts for
/// the standalone database's units: each is replaced by the linked unit of
/// the same file, or kept as a not-linked unit. The record joins the
/// report's assumptions.
struct LinkedMonkey {
    entries: Vec<CompileEntry>,
    not_linked: Vec<(String, String)>,
    record: Value,
}

fn linked_monkey(
    entries: &[CompileEntry],
    root: &Path,
    standalone: Option<&Path>,
) -> Result<LinkedMonkey, String> {
    let linked = linked_monkey_configurations(entries, root)?;
    if linked.is_empty() {
        return Err(
            "--monkey-linked: the compile database contains no Monkey sources under lib/monkey (mk_core/, mk_server/, tls/)"
                .into(),
        );
    }
    for entry in &linked {
        crate::compile_db::require_clang_driver(entry)?;
    }
    let files = linked
        .iter()
        .map(|entry| checkout_relative(&entry.file, root))
        .collect::<Result<Vec<_>, _>>()?;
    let mut replaced = Vec::new();
    let mut not_linked = Vec::new();
    let mut pairs = Vec::new();
    if let Some(path) = standalone {
        let standalone_entries =
            compile_entries(&fs::read_to_string(path).map_err(|error| error.to_string())?)?;
        let source_root = monkey_source_root(&standalone_entries)?;
        crate::input_paths::refuse_aliases(
            standalone_entries
                .iter()
                .filter(|entry| is_monkey_unit(&source_root, &entry.file)),
        )?;
        let selected = distinct_configurations(
            standalone_entries
                .into_iter()
                .filter(|entry| is_monkey_unit(&source_root, &entry.file)),
        );
        let mut seen = std::collections::BTreeSet::new();
        for entry in &selected {
            let relative = crate::input_paths::relative_within(&entry.file, &source_root)
                .ok_or_else(|| "Monkey source outside compiled root".to_owned())?;
            let file = format!("lib/monkey/{}", crate::repository_path(&relative));
            // Two standalone configurations of one file are one unit key.
            if !seen.insert(file.clone()) {
                continue;
            }
            let standalone_key = format!("{STANDALONE_MONKEY_LABEL}/{file}");
            if files.contains(&file) {
                replaced.push(serde_json::json!({
                    "standalone": standalone_key,
                    "linked": format!("{LINKED_MONKEY_LABEL}/{file}"),
                }));
            } else {
                let reason = format!(
                    "not linked: the configuration linked into fluent-bit (the run's compile database) does not compile {file}; the standalone Monkey configuration (--monkey-database) is accounted for, not analysed, under --monkey-linked"
                );
                not_linked.push(serde_json::json!({"unit": standalone_key, "reason": reason}));
                pairs.push((file, reason));
            }
        }
    }
    let record = serde_json::json!({
        "analysed": "linked",
        "label": LINKED_MONKEY_LABEL,
        "meaning": "Monkey's units (lib/monkey mk_core/ without mk_core/deps/, mk_server/, tls/) as the run's compile database configures them, which is the configuration linked into fluent-bit. A unit of the standalone Monkey database (--monkey-database) is replaced by the linked unit of the same file; one the linked configuration does not compile stays in the denominator as a not-linked Unknown unit under its own key. Nothing is dropped.",
        "units": files,
        "standalone_database": standalone,
        "replaced": replaced,
        "not_linked": not_linked,
    });
    Ok(LinkedMonkey {
        entries: linked,
        not_linked: pairs,
        record,
    })
}

/// Run the route; `Ok(true)` when any unit hit a gateway failure.
pub fn run_current_route(route: &CurrentRoute<'_>) -> Result<bool, String> {
    run_current_route_with_options(
        route,
        None,
        None,
        false,
        crate::contract_revision::ContractScanMode::Strict,
    )
}

/// Card **W45-AUDIT-CHECKPOINTS**: run the route, or, with `checkpoints`,
/// analyse it one group at a time, sealing each group into a `.qo` checkpoint
/// and composing the report from the checkpoints
/// ([`crate::checkpoint_run`]). Without `checkpoints` this is exactly
/// [`run_current_route`].
pub fn run_current_route_with_checkpoints(
    route: &CurrentRoute<'_>,
    checkpoints: Option<&crate::checkpoint_run::CheckpointOptions>,
) -> Result<bool, String> {
    run_current_route_with_options(
        route,
        checkpoints,
        None,
        false,
        crate::contract_revision::ContractScanMode::Strict,
    )
}

/// Run the configured current-revision route with optional `.qo` checkpoints
/// or the binary `.qc` function-by-function linker (`function_linker_dir`).
pub fn run_current_route_with_options(
    route: &CurrentRoute<'_>,
    checkpoints: Option<&crate::checkpoint_run::CheckpointOptions>,
    function_linker_dir: Option<&Path>,
    verbose: bool,
    contract_scan_mode: crate::contract_revision::ContractScanMode,
) -> Result<bool, String> {
    if checkpoints.is_some() && function_linker_dir.is_some() {
        return Err("checkpoint mode and function-linker mode are exclusive; choose one".into());
    }
    let stated_links = LinkMap::load_selected()?;
    // Card LINK-STANDING (rule 40): a supplied link-resolution artifact is
    // the run's resolution, derived instead of stated.
    let derived_resolution = DerivedResolution::load_selected()?;
    if stated_links.is_some() && derived_resolution.is_some() {
        return Err(format!(
            "{} and {} are exclusive: a run either states its link resolution or derives it",
            crate::cross_unit_links::SELECTION,
            crate::cross_unit_links::RESOLUTION_SELECTION
        ));
    }
    let opted = stated_links.is_some() || derived_resolution.is_some();
    // Card CURRENT-RUN-WORKER-SPIN: per-phase and per-unit progress on
    // standard error for the cross-unit route, `--verbose` runs, or when asked.
    crate::route_progress::enable_if(opted || verbose);
    if opted && route.mode.is_contracts_only() {
        return Err("cross-unit imports require configured home and caller units".into());
    }
    if opted && checkpoints.is_some() {
        return Err("cross-unit imports are not supported by checkpoint composition".into());
    }
    let root = route
        .checkout
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let profile = route.profile;
    let default_database = root.join("build/compile_commands.json");
    // Card LIBRARY-VERSION-PROBE-ROUTE-DATABASE (rule 53): a library version
    // range is probed under the databases this run analyses units from: the
    // main one and, when its units are analysed standalone, Monkey's.
    let probe_databases = crate::library_version::ProbeDatabases::Route(
        std::iter::once(route.compile_database.unwrap_or(&default_database))
            .chain(route.monkey_database.filter(|_| !route.monkey_linked))
            .map(Path::to_path_buf)
            .collect(),
    );
    let mut audit = CurrentAudit::with_probe_databases_and_scan_mode(
        &root,
        profile,
        route.contracts,
        route.mode,
        route.plugin_checkers,
        probe_databases,
        contract_scan_mode,
    )?;
    audit.set_verbose(verbose);
    if let Some(selection) = route.selection {
        audit.record_selection(selection.record());
    }
    let revision = audit.revision().to_owned();
    let mut preamble = vec![
        format!("{} {revision} (current checkout)", route.label),
        route.historical_note.to_owned(),
    ];
    if route.mode.is_contracts_only() {
        preamble.push(
            "evidence: contracts-only (resource projection from the selected contract modules; no package, verifier-host, plugin, native or pinned evidence)".to_owned()
        );
    }
    for line in &preamble {
        println!("{line}");
    }
    let database_text = fs::read_to_string(route.compile_database.unwrap_or(&default_database))
        .map_err(|error| error.to_string())?;
    let entries = compile_entries(&database_text)?;
    // Card LINK-STANDING (rule 40): the artifact must describe this database.
    let database_sha256 = qcore_schemas::sha256_hex(database_text.as_bytes());
    drop(database_text);
    // Select all groups before auditing; missing groups cannot disappear from
    // the denominator. Different commands for one file remain separate tasks.
    let mut groups: Vec<Group<'_>> = Vec::new();
    let mut group_keys: Vec<(String, String)> = Vec::new();
    let unresolved_for = |library: &qcore_schemas::profile::LibraryProfile| {
        (!library.required_evidence.is_empty()).then_some("selected library requires evidence unavailable in current-revision resource projection")
    };
    if let Some(selection) = route.selection {
        for group in &selection.groups {
            let unresolved = match profile.library(&group.library) {
                Some(library) => unresolved_for(library),
                None if route
                    .library_providers
                    .is_some_and(|table| table.slice_for(&group.library).is_ok()) =>
                {
                    None
                }
                None => {
                    return Err(format!(
                        "unit selection `{}` names library `{}`, which the source profile does not declare",
                        selection.name, group.library
                    ));
                }
            };
            let mut selected = Vec::new();
            // Card AUDIT-CANONICAL-PATHS: two selected files that locate to
            // one source would analyse its records twice; refused, named.
            let mut claimed = BTreeMap::<PathBuf, &str>::new();
            for file in &group.files {
                let configurations = select_file_configurations(&entries, &root, file)?;
                if let Some(first) = configurations.first() {
                    let located = crate::input_paths::locate(&first.file).path().to_path_buf();
                    if let Some(prior) = claimed.insert(located.clone(), file.as_str()) {
                        return Err(format!(
                            "{}: selected files `{prior}` and `{file}` of group `{}` locate to one source file {}; the audit neither merges nor double-counts them",
                            crate::input_paths::ALIAS_DIAGNOSTIC,
                            group.label(),
                            located.display()
                        ));
                    }
                }
                if configurations.is_empty() {
                    selected.push(Selected::Absent(file.as_str()));
                }
                for entry in configurations {
                    crate::compile_db::require_clang_driver(&entry)?;
                    selected.push(Selected::Configured(entry));
                }
            }
            group_keys.push((group.library.clone(), group.label().to_owned()));
            groups.push((group.label().to_owned(), selected, unresolved));
        }
    } else {
        for selection in crate::load_library_selections(&profile.directory().join("audit.json"))? {
            let library = profile
                .library(&selection.library)
                .ok_or("selected library is absent from profile")?;
            let selected = select_configurations(&entries, &root, library)?;
            if selected.is_empty() {
                return Err(format!(
                    "compile database contains no selected {} sources",
                    selection.library
                ));
            }
            for entry in &selected {
                crate::compile_db::require_clang_driver(entry)?;
            }
            let label = selection.label.unwrap_or_else(|| selection.library.clone());
            group_keys.push((selection.library, label.clone()));
            groups.push((
                label,
                selected.into_iter().map(Selected::Configured).collect(),
                unresolved_for(library),
            ));
        }
    }
    // Card CURRENT-MONKEY-LINKED-CONFIGURATION: Monkey from the main compile
    // database (the configuration linked into fluent-bit), after the
    // profile's or the selection's groups; the standalone database, when
    // given, is accounted for and not analysed.
    if route.monkey_linked {
        let linked = linked_monkey(&entries, &root, route.monkey_database)?;
        let monkey_root = root.join("lib/monkey");
        for (label, selected, _) in &groups {
            if label == LINKED_MONKEY_LABEL || label == STANDALONE_MONKEY_LABEL {
                return Err(format!(
                    "--monkey-linked: group `{label}` already uses the label of a Monkey configuration"
                ));
            }
            for unit in selected {
                let file = match unit {
                    Selected::Configured(entry) => entry.file.clone(),
                    Selected::Absent(file) => root.join(file),
                    Selected::NotLinked { file, .. } => root.join(file),
                };
                if is_monkey_unit(&monkey_root, &file) {
                    return Err(format!(
                        "--monkey-linked: group `{label}` already selects the Monkey unit {}; a unit is analysed under one configuration",
                        file.display()
                    ));
                }
            }
        }
        let line = format!(
            "{LINKED_MONKEY_LABEL}: Monkey as linked into fluent-bit ({} unit(s) of the compile database); {} standalone unit(s) replaced, {} not linked",
            linked.entries.len(),
            linked.record["replaced"].as_array().map_or(0, Vec::len),
            linked.not_linked.len()
        );
        println!("{line}");
        preamble.push(line);
        audit.record_monkey_configuration(linked.record);
        group_keys.push((LINKED_MONKEY_LABEL.into(), LINKED_MONKEY_LABEL.into()));
        groups.push((
            LINKED_MONKEY_LABEL.into(),
            linked
                .entries
                .into_iter()
                .map(Selected::Configured)
                .collect(),
            None,
        ));
        if !linked.not_linked.is_empty() {
            group_keys.push((
                STANDALONE_MONKEY_LABEL.into(),
                STANDALONE_MONKEY_LABEL.into(),
            ));
            groups.push((
                STANDALONE_MONKEY_LABEL.into(),
                linked
                    .not_linked
                    .into_iter()
                    .map(|(file, reason)| Selected::NotLinked { file, reason })
                    .collect(),
                None,
            ));
        }
    }
    let monkey = route
        .monkey_database
        .filter(|_| !route.monkey_linked)
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
            let monkey_db_sha256 = qcore_schemas::sha256_hex(text.as_bytes());
            let entries = compile_entries(&text)?;
            let source_root = monkey_source_root(&entries)?;
            // Card AUDIT-CANONICAL-PATHS: two spellings of one Monkey unit
            // are refused, never two units.
            crate::input_paths::refuse_aliases(
                entries
                    .iter()
                    .filter(|entry| is_monkey_unit(&source_root, &entry.file)),
            )?;
            let selected = distinct_configurations(
                entries
                    .into_iter()
                    .filter(|entry| is_monkey_unit(&source_root, &entry.file)),
            );
            if selected.is_empty() {
                return Err("no compiled Monkey sources selected".into());
            }
            for entry in &selected {
                crate::compile_db::require_clang_driver(entry)?;
            }
            // The copy may have been prepared at an older revision. It is usable
            // only where its actual source and adapter/header bytes still match.
            let unresolved =
                verify_monkey_source_copy(&root.join("lib/monkey"), &source_root, &selected).err();
            Ok::<_, String>((source_root, selected, unresolved, monkey_db_sha256))
        })
        .transpose()?;
    // Card MEMBER-PREPASS-OTHER-ROUTES (rule 12n; user decisions R1, F1),
    // Card LINKER-RUN-MEMBER-FACTS, Card LINKER-SYNC-CENSUS, and
    // Card CHECKPOINT-RESUME-REPAYS-PREPASSES: before any unit is analysed,
    // read (or reuse from checkpoint) the member facts and sync pre-pass of
    // every unit of the route's compile database and of the Monkey units it
    // analyses.
    if function_linker_dir.is_some() {
        crate::linker_parity::refuse_unsupported_opt_ins()?;
    }
    let mut prepass_record = None;
    {
        let mut prepass_entries = entries.clone();
        if let Some((_, monkey_entries, _, _)) = &monkey {
            prepass_entries.extend(monkey_entries.iter().cloned());
        }
        let scope = crate::member_prepass::load_scope(profile.directory())?;
        if function_linker_dir.is_none() {
            // Card OUTER-CONTRACT (rule 31): what each loader's binders reach.
            crate::outer_selection::compute_reach(&prepass_entries)?;
        }
        let prepass_jobs = if function_linker_dir.is_some() {
            safe_isolated_worker_jobs(route.jobs)
        } else {
            route.jobs
        };
        let (prepass, sync_prepass) = if function_linker_dir.is_none()
            && let Some(options) = checkpoints
        {
            crate::checkpoint_run::validate_environment()?;
            let scope_path = profile.directory().join(crate::member_prepass::SCOPE_FILE);
            let monkey_db_sha256 = monkey.as_ref().map(|(_, _, _, sha)| sha.as_str());
            let (member, sync, record) = crate::checkpoint_run::load_or_compute_prepasses(
                route,
                &audit,
                &root,
                &database_sha256,
                monkey_db_sha256,
                &prepass_entries,
                &scope,
                &scope_path,
                options,
                verbose,
            )?;
            prepass_record = Some(record);
            (member, sync)
        } else {
            let prepass_started = std::time::Instant::now();
            if verbose {
                eprintln!(
                    "[current-audit] member facts pre-pass: {} unit(s), {} worker(s)",
                    prepass_entries.len(),
                    prepass_jobs
                );
            }
            let prepass_phase = crate::route_progress::Phase::begin(
                "member facts pre-pass",
                prepass_entries.len(),
                prepass_jobs,
            );
            let prepass = crate::member_prepass::run(
                &prepass_entries,
                audit.contracts(),
                &scope,
                Some(&root),
                prepass_jobs,
            );
            prepass_phase.end(if prepass.is_some() { "read" } else { "not run" });
            if verbose {
                eprintln!(
                    "[current-audit] member facts pre-pass complete in {} ms",
                    prepass_started.elapsed().as_millis()
                );
            }
            let sync_prepass = {
                let sync_started = std::time::Instant::now();
                if verbose {
                    eprintln!(
                        "[current-audit] sync pre-pass: {} unit(s)",
                        prepass_entries.len()
                    );
                }
                let sync_phase = crate::route_progress::Phase::begin(
                    "sync pre-pass",
                    prepass_entries.len(),
                    route.jobs,
                );
                let sync_prepass =
                    crate::sync_prepass::run_for_entries(&prepass_entries, audit.contracts());
                sync_phase.end(if sync_prepass.is_some() {
                    "read"
                } else {
                    "not run"
                });
                if verbose {
                    eprintln!(
                        "[current-audit] sync pre-pass complete in {} ms",
                        sync_started.elapsed().as_millis()
                    );
                    if let Some(prepass) = &sync_prepass {
                        eprintln!("[current-audit] sync pre-pass: {}", prepass.path_cuts);
                    }
                }
                sync_prepass
            };
            (prepass, sync_prepass)
        };
        if let Some(prepass) = prepass {
            // The line joins the preamble a checkpoint composer prints.
            preamble.push(crate::member_prepass::announce(
                &prepass,
                audit.contracts(),
            )?);
            audit.set_member_prepass(prepass);
        }
        if let Some(sync_prepass) = sync_prepass {
            audit.set_sync_prepass(sync_prepass);
        }
        drop(prepass_entries);
    }
    // Card W44-AUDIT-PARALLEL-UNITS: every selected configuration is one task,
    // in exactly the order the sequential loops visited them. Tasks may be
    // analysed concurrently; their console lines, report rows and tallies are
    // folded strictly in this order, and a group's header is printed just
    // before its first configuration's lines, where the loops printed it.
    let mut headers = Vec::new();
    let mut tasks = Vec::new();
    for (library, selected, unresolved) in &groups {
        headers.push(format!(
            "{library}: {} selected compilation configuration(s)",
            selected.len()
        ));
        for selected in selected {
            let (expected_source, input) = match selected {
                Selected::Configured(entry) => {
                    (Ok(entry.file.clone()), TaskInput::Configured(entry))
                }
                Selected::Absent(file) => (Ok(root.join(file)), TaskInput::Absent(file)),
                Selected::NotLinked { file, reason } => {
                    (Ok(root.join(file)), TaskInput::NotLinked(file, reason))
                }
            };
            tasks.push(ConfiguredTask {
                group: headers.len() - 1,
                library: library.as_str(),
                expected_source,
                input,
                unresolved: *unresolved,
            });
        }
    }
    if let Some((source_root, entries, unresolved, _)) = &monkey {
        group_keys.push(("monkey-libevent".into(), "monkey-libevent".into()));
        headers.push(format!(
            "monkey-libevent: {} selected compilation configuration(s)",
            entries.len()
        ));
        for entry in entries {
            let expected_source = crate::input_paths::relative_within(&entry.file, source_root)
                .map(|relative| root.join("lib/monkey").join(relative))
                .ok_or_else(|| "Monkey source outside compiled root".to_owned());
            tasks.push(ConfiguredTask {
                group: headers.len() - 1,
                library: "monkey-libevent",
                expected_source,
                input: TaskInput::Configured(entry),
                unresolved: unresolved.as_deref(),
            });
        }
    }
    // Card LINK-STANDING (rule 40): the run-level conditions (database and
    // bound digests), then the home-level conditions against the route's own
    // configurations. A refused artifact leaves every call uncontracted.
    let mut derived = None;
    let mut link_refused = None;
    let mut link_refused_standing: Option<(String, String)> = None;
    let cross_unit_links = match derived_resolution {
        None => stated_links,
        Some(resolution) => match resolution.verify(&database_sha256) {
            Err((refusal, detail)) => {
                println!(
                    "cross-unit import phase refused: {}: {detail}",
                    refusal.phrase()
                );
                link_refused_standing = Some((
                    resolution.artifact_sha256.clone(),
                    format!("{}: {detail}", refusal.phrase()),
                ));
                link_refused = Some(serde_json::json!({
                    "evidence": "derived",
                    "refused": refusal.phrase(),
                    "detail": detail,
                    "artifact": resolution.path,
                    "artifact_sha256": resolution.artifact_sha256,
                }));
                None
            }
            Ok(()) => {
                let route_units = tasks
                    .iter()
                    .filter_map(|task| match (&task.expected_source, task.input) {
                        (Ok(expected_source), TaskInput::Configured(entry)) => {
                            crate::input_paths::relative_within(expected_source, &root).map(
                                |file| {
                                    (
                                        format!(
                                            "{}/{}",
                                            task.library,
                                            crate::repository_path(&file)
                                        ),
                                        crate::cross_unit_links::ConfigurationIdentity::of(entry),
                                    )
                                },
                            )
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let found = resolution.derive(&route_units);
                println!(
                    "cross-unit link resolution derived (rule 40) from {} (sha256 {}): {} home(s); refused {}",
                    resolution.path.display(),
                    resolution.artifact_sha256,
                    found.map.requested().len(),
                    found.refused_by_reason()
                );
                let map = found.map.clone();
                derived = Some(found);
                (!map.requested().is_empty()).then_some(map)
            }
        },
    };
    let parallel_table = crate::parallel_race_pass::resolve_parallel_contracts(
        audit.contracts(),
        route.parallel_races,
    )?;
    let array_bounds_table = crate::array_bounds_pass::resolve_array_bounds_contracts(
        audit.contracts(),
        route.array_bounds || !route.bounds_providers.is_empty(),
        route.bounds_providers,
        qcore_contract::audited_project::AuditedProject::checkout(route.checkout),
    )?;
    let run_parallel_pass = |table: &qcore_contract::parallel_contract::ParallelContractTable| -> Result<usize, String> {
        let (required_entries, supplemental_entries, skipped_missing) =
            collect_parallel_entries(&tasks, &entries);
        if verbose && skipped_missing > 0 {
            eprintln!(
                "[parallel-races] skipped {skipped_missing} unselected missing compile_commands.json unit(s) (e.g. unbuilt generated sources)"
            );
        }
        let report = crate::parallel_race_pass::run_for_entries_with_supplemental(
            &required_entries,
            &supplemental_entries,
            table,
            verbose,
        )?;
        Ok(crate::parallel_race_pass::blocking_unsafe_count(
            &report,
            route.parallel_fail_on_severity,
        ))
    };
    let run_array_bounds_pass =
        |table: &qcore_contract::array_bounds_contract::ArrayBoundsContractTable| -> Result<usize, String> {
            let mut seen = std::collections::BTreeSet::new();
            let mut array_entries: Vec<CompileEntry> = Vec::new();
            for task in &tasks {
                if let TaskInput::Configured(entry) = task.input
                    && seen.insert(entry.file.clone())
                {
                    array_entries.push(entry.clone());
                }
            }
            let report =
                crate::array_bounds_pass::run_for_entries(&array_entries, table, false, verbose)?;
            Ok(report.unsafe_accesses)
        };
    if let Some(fragments_dir) = function_linker_dir {
        let linker_failures = run_function_linker_route(
            route,
            &mut audit,
            &root,
            &tasks,
            cross_unit_links.as_ref(),
            derived.as_ref(),
            link_refused_standing.as_ref(),
            fragments_dir,
            verbose,
        )?;
        let parallel_race_failures = match &parallel_table {
            Some(table) => run_parallel_pass(table)?,
            None => 0,
        };
        let array_bounds_failures = match &array_bounds_table {
            Some(table) => run_array_bounds_pass(table)?,
            None => 0,
        };
        return Ok(linker_failures || parallel_race_failures != 0 || array_bounds_failures != 0);
    }
    if let Some(options) = checkpoints {
        let unresolved = groups
            .iter()
            .map(|(_, _, unresolved)| *unresolved)
            .chain(
                monkey
                    .iter()
                    .map(|(_, _, unresolved, _)| unresolved.as_deref()),
            )
            .collect::<Vec<_>>();
        let plan = crate::checkpoint_run::RoutePlan {
            preamble,
            headers,
            unresolved,
            tasks,
        };
        // Card W45-REFUTED-CONTRACT-WITHDRAWAL & FL-02: phase one under the
        // loaded contracts (custody and bounds); when either table is not
        // empty, every group again under both tables, whose digests join each
        // group's identity.
        // Card FQ-40: only the last phase's outputs are published.
        return crate::checkpoint_run::two_phases(|tables| {
            match tables {
                None => {
                    audit.set_refuted_table(
                        &qcore_schemas::contract_refutation::RefutationTable::new(),
                    );
                    crate::bounds_selection::apply_refutation_table(
                        &std::collections::BTreeSet::new(),
                    );
                }
                Some((found, bounds_found)) => {
                    audit.set_refuted_table(found);
                    crate::bounds_selection::apply_refutation_table(bounds_found);
                }
            }
            crate::checkpoint_run::run(
                route,
                &audit,
                plan.clone(),
                options,
                prepass_record.as_ref(),
            )
        });
    }
    if let Some(library_table) = route.library_providers {
        if opted {
            return Err(
                "cross-unit imports are not supported with per-library provider scoping".into(),
            );
        }
        let mut accumulated_refutations =
            qcore_schemas::contract_refutation::RefutationTable::new();
        for (group_idx, header) in headers.iter().enumerate() {
            let slice_started = std::time::Instant::now();
            let (library_name, label) = &group_keys[group_idx];
            let slice_providers = library_table
                .slice_for(label)
                .or_else(|_| library_table.slice_for(library_name))?;
            audit.activate_slice_contracts(&slice_providers.input)?;
            let slice_tasks: Vec<ConfiguredTask<'_>> = tasks
                .iter()
                .filter(|task| task.group == group_idx)
                .cloned()
                .collect();
            if verbose {
                eprintln!(
                    "[current-audit] slice {label}: auditing {} unit(s), {} worker(s)",
                    slice_tasks.len(),
                    route.jobs
                );
            }
            let slice_dispatch = task_dispatch(&slice_tasks);
            let base_refutations: qcore_schemas::contract_refutation::RefutationTable =
                accumulated_refutations
                    .iter()
                    .filter(|(name, _)| {
                        qcore_c_gateway::contract_dependencies::declared(audit.contracts(), name)
                    })
                    .map(|(name, entry)| (name.clone(), entry.clone()))
                    .collect();
            let phases = crate::refuted_contracts::run_two_phases_with_bounds(
                |table| {
                    let mut effective = base_refutations.clone();
                    effective.extend(table.iter().map(|(k, v)| (k.clone(), v.clone())));
                    audit.set_refuted_table(&effective);
                    let progress = crate::route_progress::Phase::begin(
                        if table.is_empty() {
                            format!("slice {label} (loaded contracts)")
                        } else {
                            format!("slice {label} (refutation table)")
                        },
                        slice_tasks.len(),
                        route.jobs,
                    );
                    let mut outcomes = Vec::new();
                    let stopped = run_ordered(
                        slice_tasks.clone(),
                        route.jobs,
                        Some(slice_dispatch.clone()),
                        |task| {
                            let outcome = progress
                                .unit(&task_label(&root, &task), || evaluate_task(&audit, &task))
                                .park();
                            (task.group, outcome)
                        },
                        |(group, outcome): (usize, crate::current::ParkedEntryOutcome)| {
                            let failed = outcome.result.is_err();
                            outcomes.push((group, outcome));
                            if failed { Err(()) } else { Ok(()) }
                        },
                    )
                    .err();
                    progress.end(if stopped.is_some() {
                        "stopped at a failed unit"
                    } else {
                        ""
                    });
                    (outcomes, stopped)
                },
                |outcomes| {
                    let mut found = base_refutations.clone();
                    found.extend(retained_refutations(
                        outcomes
                            .iter()
                            .filter_map(|(_, outcome)| outcome.result.as_ref().ok())
                            .map(|products| &products.report.refutations),
                    ));
                    found
                },
                |outcomes| {
                    retained_bounds(
                        outcomes
                            .iter()
                            .filter_map(|(_, outcome)| outcome.result.as_ref().ok())
                            .map(|products| &products.report.bounds_refutations),
                    )
                },
            )?;
            accumulated_refutations.extend(base_refutations);
            accumulated_refutations.extend(phases.applied);
            println!("{header}");
            if verbose {
                eprintln!(
                    "[current-audit] slice {label}: complete in {} ms",
                    slice_started.elapsed().as_millis()
                );
            }
            for (_, outcome) in phases.results {
                print!("{}", outcome.output);
                audit.absorb_entry(outcome.result?.restore()?)?;
            }
            crate::contract_dependencies::clear_premises_cache();
        }
        audit.restore_run_contracts(
            &library_table.union_input,
            &accumulated_refutations,
            library_table.record(),
        )?;
        let counts = audit.finish(route.diagnostic_report)?;
        // Card FB-LEDGER-ROUTE-WIRING (rule 92): the opt-in ledger property.
        write_ledger_selection(&root, &revision, profile, &groups, &entries)?;
        write_unknown_sidecars(
            &unknown_sidecar(&revision, route.historical_reference_revision),
            route.diagnostic_report,
            route.monkey_source_report,
            route.binding_directory,
        )?;
        let parallel_race_failures = match &parallel_table {
            Some(table) => run_parallel_pass(table)?,
            None => 0,
        };
        let array_bounds_failures = match &array_bounds_table {
            Some(table) => run_array_bounds_pass(table)?,
            None => 0,
        };
        return Ok(counts.gateway_failures != 0
            || parallel_race_failures != 0
            || array_bounds_failures != 0);
    }
    let mut printed_headers = 0;
    let dispatch = task_dispatch(&tasks);
    // Card W45-REFUTED-CONTRACT-WITHDRAWAL: every task is analysed under the
    // loaded contracts and, when a body refutes its own declaration, once more
    // under the refutation table; only the published phase is printed and
    // folded, in task order, stopping at its first error as before.
    let phases = crate::refuted_contracts::run_two_phases_with_bounds(
        |table| {
            audit.set_refuted_table(table);
            let progress = crate::route_progress::Phase::begin(
                if table.is_empty() {
                    "units under the loaded contracts"
                } else {
                    "units under the refutation table"
                },
                tasks.len(),
                route.jobs,
            );
            let mut outcomes = Vec::new();
            let stopped = run_ordered(
                tasks.clone(),
                route.jobs,
                Some(dispatch.clone()),
                |task| {
                    let outcome = progress
                        .unit(&task_label(&root, &task), || evaluate_task(&audit, &task))
                        .park();
                    (task.group, outcome)
                },
                |(group, outcome): (usize, crate::current::ParkedEntryOutcome)| {
                    let failed = outcome.result.is_err();
                    outcomes.push((group, outcome));
                    if failed { Err(()) } else { Ok(()) }
                },
            )
            .err();
            progress.end(if stopped.is_some() {
                "stopped at a failed unit"
            } else {
                ""
            });
            (outcomes, stopped)
        },
        |outcomes| {
            retained_refutations(
                outcomes
                    .iter()
                    .filter_map(|(_, outcome)| outcome.result.as_ref().ok())
                    .map(|products| &products.report.refutations),
            )
        },
        // Card CG16-BOUNDS-TRANSPORT-AND-CHUNKIO-NEIGHBOURS (rule 14h).
        |outcomes| {
            retained_bounds(
                outcomes
                    .iter()
                    .filter_map(|(_, outcome)| outcome.result.as_ref().ok())
                    .map(|products| &products.report.bounds_refutations),
            )
        },
    )?;
    audit.set_refuted_table(&phases.applied);
    let mut published = phases.results;
    if let Some(links) = &cross_unit_links {
        let mut exports = Vec::new();
        let mut definitions = Vec::new();
        let mut census_complete = true;
        // Card CURRENT-RUN-WORKER-SPIN: the units are scanned concurrently
        // and folded strictly in task order, stopping at the first error in
        // that order, exactly as the sequential loop did.
        let progress =
            crate::route_progress::Phase::begin("cross-unit home export", tasks.len(), route.jobs);
        let derived_here = derived.as_ref();
        run_ordered(
            tasks.clone(),
            route.jobs,
            Some(dispatch.clone()),
            |task| match (&task.expected_source, task.input) {
                // Card LINK-STANDING-SELECTION-TWO-CONFIGURATION-KEYS (rule
                // 40): a configuration the derived resolution shows outside
                // the link (recorded, no link input attributed to it) exports
                // and defines nothing the link could choose, as a not-linked
                // standalone unit below.
                (Ok(_), TaskInput::Configured(entry))
                    if derived_here.is_some_and(|derived| {
                        derived.outside_the_link(
                            &crate::cross_unit_links::ConfigurationIdentity::of(entry),
                        )
                    }) =>
                {
                    Some(Ok((Vec::new(), Vec::new(), true)))
                }
                (Ok(expected_source), TaskInput::Configured(entry)) => {
                    Some(progress.unit(&task_label(&root, &task), || {
                        audit.export_cross_unit_home(task.library, expected_source, entry, links)
                    }))
                }
                // Card CURRENT-MONKEY-LINKED-CONFIGURATION: a not-linked
                // standalone unit is outside the linked program, so it
                // exports and defines nothing the link could choose.
                (_, TaskInput::NotLinked(..)) => Some(Ok((Vec::new(), Vec::new(), true))),
                _ => None,
            },
            |scan| {
                match scan {
                    Some(scan) => {
                        let (found_exports, found_definitions, complete) = scan?;
                        exports.extend(found_exports);
                        definitions.extend(found_definitions);
                        census_complete &= complete;
                    }
                    None => census_complete = false,
                }
                Ok::<(), String>(())
            },
        )?;
        progress.end(&format!("{} home export(s)", exports.len()));
        let (environment, homes) = if census_complete {
            links.select(exports, definitions, audit.contracts())
        } else {
            println!("cross-unit import phase refused: incomplete definition census");
            (audit.contracts().clone(), Vec::new())
        };
        if !homes.is_empty() {
            match derived.take() {
                Some(derived) => audit.set_cross_unit_derived(environment, homes, derived),
                None => audit.set_cross_unit(environment, homes, links),
            }
            let progress =
                crate::route_progress::Phase::begin("cross-unit import", tasks.len(), route.jobs);
            let mut promoted = Vec::new();
            let stopped = run_ordered(
                tasks.clone(),
                route.jobs,
                Some(dispatch.clone()),
                |task| {
                    let outcome = progress
                        .unit(&task_label(&root, &task), || evaluate_task(&audit, &task))
                        .park();
                    (task.group, outcome)
                },
                |(group, outcome): (usize, crate::current::ParkedEntryOutcome)| {
                    let failed = outcome.result.is_err();
                    promoted.push((group, outcome));
                    if failed { Err(()) } else { Ok(()) }
                },
            )
            .is_err();
            progress.end(if stopped {
                "stopped at a failed unit"
            } else {
                ""
            });
            let new_refutations = retained_refutations(
                promoted
                    .iter()
                    .filter_map(|(_, outcome)| outcome.result.as_ref().ok())
                    .map(|products| &products.report.refutations),
            );
            if !stopped && promoted.len() == tasks.len() && new_refutations == phases.applied {
                published = promoted;
            } else {
                // A newly refuted declaration may have supported a home
                // summary. Keep the already settled baseline phase instead.
                audit.set_refuted_table(&phases.applied);
                println!(
                    "cross-unit import phase refused: incomplete run or changed refutation table"
                );
            }
        }
    }
    if let Some(refused) = link_refused {
        audit.record_link_resolution_refused(refused);
    }
    for (group, outcome) in published {
        for header in &headers[printed_headers..=group] {
            println!("{header}");
        }
        printed_headers = printed_headers.max(group + 1);
        print!("{}", outcome.output);
        audit.absorb_entry(outcome.result?.restore()?)?;
    }
    for header in &headers[printed_headers..] {
        println!("{header}");
    }
    let counts = audit.finish(route.diagnostic_report)?;
    // Card FB-LEDGER-ROUTE-WIRING (rule 92): the opt-in ledger property.
    write_ledger_selection(&root, &revision, profile, &groups, &entries)?;
    write_unknown_sidecars(
        &unknown_sidecar(&revision, route.historical_reference_revision),
        route.diagnostic_report,
        route.monkey_source_report,
        route.binding_directory,
    )?;
    let parallel_race_failures = match &parallel_table {
        Some(table) => run_parallel_pass(table)?,
        None => 0,
    };
    let array_bounds_failures = match &array_bounds_table {
        Some(table) => run_array_bounds_pass(table)?,
        None => 0,
    };
    Ok(counts.gateway_failures != 0 || parallel_race_failures != 0 || array_bounds_failures != 0)
}

/// Card FB-LEDGER-ROUTE-WIRING (rule 92): the ledger property over the run's
/// selected configurations and its compile database; nothing when unselected.
fn write_ledger_selection(
    root: &Path,
    revision: &str,
    profile: &LoadedProfile,
    groups: &[Group<'_>],
    entries: &[CompileEntry],
) -> Result<(), String> {
    let selected = groups
        .iter()
        .flat_map(|(_, selected, _)| selected)
        .filter_map(|selected| match selected {
            Selected::Configured(entry) => Some(entry),
            _ => None,
        })
        .collect::<Vec<_>>();
    crate::ledger_selection::write_selection(
        root,
        revision,
        profile.directory(),
        &selected,
        entries,
    )
}

/// One task's analysis: exactly what the whole-run fold computes for it.
/// Card CURRENT-RUN-WORKER-SPIN: a task's progress label, its file named
/// below the checkout when it lies there.
fn task_label(root: &Path, task: &ConfiguredTask<'_>) -> String {
    let file = match (&task.expected_source, task.input) {
        (_, TaskInput::Absent(file) | TaskInput::NotLinked(file, _)) => {
            return format!("{}/{file}", task.library);
        }
        (Ok(source), _) => source.as_path(),
        (Err(_), TaskInput::Configured(entry)) => entry.file.as_path(),
    };
    let file = file.strip_prefix(root).unwrap_or(file);
    format!("{}/{}", task.library, file.display())
}

pub(crate) fn prepare_task(
    audit: &CurrentAudit,
    task: &ConfiguredTask<'_>,
) -> Result<crate::current::PreparedEntry, String> {
    match (&task.expected_source, task.input) {
        (_, TaskInput::Absent(file)) => audit.prepare_absent(file),
        (_, TaskInput::NotLinked(file, reason)) => audit.prepare_not_linked(file, reason),
        (Ok(expected_source), TaskInput::Configured(entry)) => {
            audit.prepare_entry(expected_source, entry, task.unresolved)
        }
        (Err(error), TaskInput::Configured(_)) => Err(error.clone()),
    }
}

pub(crate) fn evaluate_prepared_task(
    audit: &CurrentAudit,
    task: &ConfiguredTask<'_>,
    prepared: Result<crate::current::PreparedEntry, String>,
) -> EntryOutcome {
    match prepared {
        Ok(prepared) => {
            let entry = match task.input {
                TaskInput::Configured(entry) => Some(entry),
                TaskInput::Absent(_) | TaskInput::NotLinked(..) => None,
            };
            audit.evaluate_prepared_entry(task.library, entry, prepared)
        }
        Err(error) => EntryOutcome {
            output: String::new(),
            result: Err(error),
        },
    }
}

pub(crate) fn evaluate_task(audit: &CurrentAudit, task: &ConfiguredTask<'_>) -> EntryOutcome {
    evaluate_prepared_task(audit, task, prepare_task(audit, task))
}

/// Start the largest units first; dispatch moves wall time only.
pub(crate) fn task_dispatch(tasks: &[ConfiguredTask<'_>]) -> Vec<usize> {
    crate::parallel::heaviest_first(
        &tasks
            .iter()
            .map(|task| match task.input {
                TaskInput::Configured(entry) => source_weight(entry),
                TaskInput::Absent(_) | TaskInput::NotLinked(..) => 0,
            })
            .collect::<Vec<_>>(),
    )
}

/// The explicit Unknown record that replaces historical sidecars.
pub(crate) fn unknown_sidecar(revision: &str, historical_reference_revision: &str) -> Value {
    serde_json::json!({
        "schema_version": 1, "source_revision": revision, "status": "Unknown",
        "reason": "historical source/native/provider evidence is not admitted by the current-revision resource audit",
        "historical_reference_revision": historical_reference_revision,
        "results": [], "callbacks": [], "wrappers": [], "backend_teardown": [],
    })
}

/// Replace old sidecars explicitly: success must not leave old Checked
/// evidence adjacent to a new-revision resource inventory at the same paths.
pub(crate) fn write_unknown_sidecars(
    unknown: &Value,
    diagnostic_report: Option<&Path>,
    monkey_source_report: Option<&Path>,
    binding_directory: Option<&Path>,
) -> Result<(), String> {
    let write = |path: &Path| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(
            path,
            serde_json::to_vec_pretty(unknown).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())
    };
    if let Some(path) = diagnostic_report {
        write(&path.with_extension("chunk-contracts.json"))?;
        write(&path.with_extension("source-effects.json"))?;
    }
    if let Some(path) = monkey_source_report {
        write(path)?;
    }
    if let Some(path) = binding_directory {
        write(&path.join("monkey_binding_result.json"))?;
    }
    Ok(())
}

/// The historical reference revision of a profile's audited groups: the pin
/// commit their libraries share, or every distinct pin commit joined by `,`.
pub fn historical_reference_revision(profile: &LoadedProfile) -> Result<String, String> {
    let libraries = crate::load_library_selections(&profile.directory().join("audit.json"))?
        .into_iter()
        .map(|selection| selection.library)
        .collect::<Vec<_>>();
    historical_reference_revision_of(profile, &libraries)
}

/// [`historical_reference_revision`] over named libraries: the groups of an
/// explicit unit selection (card W45-FB-SYSTEM-SELECTION).
pub fn historical_reference_revision_of(
    profile: &LoadedProfile,
    libraries: &[String],
) -> Result<String, String> {
    let mut commits = std::collections::BTreeSet::new();
    for library in libraries {
        let pin = profile
            .pin_for(library)
            .or_else(|| {
                let pins = &profile.manifest().pins;
                (pins.len() == 1).then(|| pins.values().next()).flatten()
            })
            .ok_or_else(|| format!("selected library `{library}` has no pin"))?;
        commits.insert(pin.git_commit.clone());
    }
    Ok(commits.into_iter().collect::<Vec<_>>().join(","))
}

/// Every distinct configuration of one exact selected file (card
/// W45-FB-SYSTEM-SELECTION): `select_configurations`' exact-file arm, with
/// the static and shared variants kept as separate units. Card
/// AUDIT-CANONICAL-PATHS: records match by located path, two spellings of the
/// file are refused (`input-path-alias`), and a selected file that resolves
/// outside the checkout is refused with the route's outside diagnostic.
fn select_file_configurations(
    entries: &[CompileEntry],
    checkout: &Path,
    file: &str,
) -> Result<Vec<CompileEntry>, String> {
    let target = checkout.join(file);
    if crate::input_paths::place(&target, checkout) == crate::input_paths::Placement::Escapes {
        return Err(format!("source outside current checkout: {file}"));
    }
    Ok(crate::current::distinct_configurations(
        crate::input_paths::select_exact(entries, &target)?
            .into_iter()
            .cloned(),
    ))
}

/// A unit's scheduling weight: its source size in bytes, which ranks analysis
/// time closely on the pinned corpus. An unreadable file weighs nothing here;
/// reading it fails in its own unit, at its own position.
#[must_use]
pub fn source_weight(entry: &CompileEntry) -> u64 {
    fs::metadata(&entry.file).map_or(0, |metadata| metadata.len())
}

/// The Monkey source root of a forced-Libevent Monkey database: the parent of
/// `mk_core/`, found through `mk_core/mk_event.c`, which must be compiled with
/// `-DMK_EVENT_LOOP_LIBEVENT`.
pub fn monkey_source_root(entries: &[CompileEntry]) -> Result<PathBuf, String> {
    let event_entry = entries
        .iter()
        .find(|entry| entry.file.ends_with("mk_core/mk_event.c"))
        .ok_or("Monkey compile database has no mk_core/mk_event.c entry")?;
    let options = compiler_options(event_entry)?;
    if !options
        .definitions
        .iter()
        .any(|definition| definition == "MK_EVENT_LOOP_LIBEVENT")
    {
        return Err("Monkey mk_event.c was not compiled with -DMK_EVENT_LOOP_LIBEVENT".into());
    }
    event_entry
        .file
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            format!(
                "could not derive Monkey source root from {}",
                event_entry.file.display()
            )
        })
}

/// Whether `file` is an audited Monkey unit under `source_root`.
#[must_use]
pub fn is_monkey_unit(source_root: &Path, file: &Path) -> bool {
    // Card AUDIT-CANONICAL-PATHS: membership by located path; the root is
    // derived from the same database, so a consistent spelling places as
    // before.
    let crate::input_paths::Placement::Inside(placed) =
        crate::input_paths::place(file, source_root)
    else {
        return false;
    };
    let relative = placed.canonical;
    if file.extension().is_none_or(|extension| extension != "c") {
        return false;
    }
    // By path components, not text: the located path is spelled with the
    // host's separator (`mk_core\mk_event.c` on Windows).
    (relative.starts_with("mk_core") && !relative.starts_with(Path::new("mk_core").join("deps")))
        || relative.starts_with("mk_server")
        || relative.starts_with("tls")
}

/// The compiled Monkey copy must equal the checkout's `lib/monkey` bytes for
/// every compiled source and for the textually included adapter and headers.
pub fn verify_monkey_source_copy(
    canonical_root: &Path,
    compiled_root: &Path,
    entries: &[CompileEntry],
) -> Result<(), String> {
    for entry in entries {
        let relative = crate::input_paths::relative_within(&entry.file, compiled_root)
            .ok_or_else(|| format!("source is outside Monkey root: {}", entry.file.display()))?;
        let canonical = canonical_root.join(&relative);
        let compiled = fs::read(&entry.file)
            .map_err(|error| format!("could not read {}: {error}", entry.file.display()))?;
        let expected = fs::read(&canonical)
            .map_err(|error| format!("could not read {}: {error}", canonical.display()))?;
        if compiled != expected {
            return Err(format!(
                "compiled Monkey source differs from pinned Fluent Bit source: {}",
                relative.display()
            ));
        }
    }
    // The adapter is textually included, so it is absent from the standalone
    // command list. Bind its body, layout and core macro headers explicitly.
    for relative in [
        "mk_core/mk_event_libevent.c",
        "include/monkey/mk_core/mk_event.h",
        "include/monkey/mk_core/mk_event_libevent.h",
        "include/monkey/mk_core/mk_macros.h",
        "include/monkey/mk_core/mk_memory.h",
        "include/monkey/mk_core/mk_limits.h",
        "include/monkey/mk_core/mk_list.h",
    ] {
        let compiled = fs::read(compiled_root.join(relative)).map_err(|error| error.to_string())?;
        let expected =
            fs::read(canonical_root.join(relative)).map_err(|error| error.to_string())?;
        if compiled != expected {
            return Err(format!(
                "compiled Monkey callback source/layout differs from pinned source: {relative}"
            ));
        }
    }
    Ok(())
}

/// Write a run's invocation provenance beside its report (card
/// W44-QUIRIN-AUDIT-PROVIDERS): what the retired Cycle 19 preparation
/// wrapper used to record in `audit-command.json`, now written by the command
/// itself.
///
/// Card FQ-63 (`W45-SUBCOMMAND-HOST-REPORT-TRUST`): the record binds the
/// report it sits beside. Each caller writes it after the report, so it adds
/// the report's SHA-256 as `report_sha256` (unless the caller already named
/// one); a later `quirin-audit` subcommand accepts host verdicts from that
/// report as `--audit-report` only while the digest still matches.
pub fn write_invocation(report: &Path, invocation: &Value) -> Result<(), String> {
    let path = report.with_extension("invocation.json");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut invocation = invocation.clone();
    if let Some(record) = invocation.as_object_mut()
        && !record.contains_key("report_sha256")
        && report.is_file()
    {
        let report_bytes =
            fs::read(report).map_err(|error| format!("{}: {error}", report.display()))?;
        record.insert(
            "report_sha256".to_owned(),
            Value::String(qcore_schemas::sha256_hex(&report_bytes)),
        );
    }
    let mut bytes = serde_json::to_vec_pretty(&invocation).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))
}

pub(crate) fn retained_refutations<'a>(
    tables: impl Iterator<Item = &'a qcore_schemas::contract_refutation::RefutationTable>,
) -> qcore_schemas::contract_refutation::RefutationTable {
    tables.fold(
        Default::default(),
        qcore_schemas::contract_refutation::union,
    )
}

/// Execute `quirin-audit current --function-linker DIR`:
/// 1. Extract every selected TU one-by-one into compact `postcard` binary `.qc`
///    function fragments and unit manifests, dropping Clang AST & TU buffers
///    after each unit.
/// 2. Link-audit one SCC at a time with bounded single-SCC residency and
///    surgical caller-only relinking on refuted contracts.
#[allow(clippy::too_many_arguments)]
fn run_function_linker_route(
    route: &CurrentRoute<'_>,
    audit: &mut CurrentAudit,
    root: &Path,
    tasks: &[ConfiguredTask<'_>],
    links: Option<&LinkMap>,
    derived: Option<&crate::cross_unit_links::Derived>,
    link_refused_standing: Option<&(String, String)>,
    fragments_dir: &Path,
    verbose: bool,
) -> Result<bool, String> {
    use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
    use qcore_c_gateway::fragment_symbols::UnitSymbols;
    use qcore_c_gateway::function_fragment::{
        BinaryFragmentStore, UnitFragmentManifest, UnitIdentity,
    };
    use qcore_c_gateway::function_linker::ExternalLinkPremise;
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, LegacyFunctionScope};
    use std::time::Instant;

    let started = Instant::now();
    struct FileCleanup(Option<PathBuf>);
    impl Drop for FileCleanup {
        fn drop(&mut self) {
            if let Some(path) = &self.0 {
                let _ = fs::remove_file(path);
            }
        }
    }
    // Card FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT (rule 110): what the route does not
    // publish is refused, never silently omitted.
    crate::linker_parity::refuse_unsupported_opt_ins()?;
    let store = BinaryFragmentStore::new(fragments_dir, MAX_OBJECT_BYTES)?;
    let compiler_identity =
        serde_json::to_value(audit.compiler()).map_err(|error| error.to_string())?;
    let plugin_links = audit.plugin_links();
    let plugin_links_sha256 = plugin_links
        .as_ref()
        .map(|links| links.digest())
        .transpose()?;
    let isolated_exe = std::env::current_exe().ok().filter(|exe| {
        exe.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|stem| stem == "quirin-audit")
    });
    // Persist the pre-pass member facts + precomputed `RunEvidence` once to a
    // content-addressed `.qm` binary file on disk and immediately drop the
    // full `RunMemberFacts` (with per-unit `lifetime_source`, ~95.9% of heap
    // size) from the coordinator before Stage 1 workers spawn.
    let (run_member_facts, member_facts_sha256, shared_member_facts_qm) =
        match audit.take_member_prepass() {
            Some(prepass) => {
                let sha = crate::member_prepass::facts_sha256(&prepass.facts)?;
                let qm = if isolated_exe.is_some() {
                    Some(crate::linker_parity::write_worker_member_facts_qm(
                        fragments_dir,
                        &prepass.facts,
                        audit.contracts(),
                    )?)
                } else {
                    None
                };
                let stripped = if isolated_exe.is_some() {
                    std::sync::Arc::new(prepass.facts.without_lifetime_source())
                } else {
                    prepass.facts.clone()
                };
                drop(prepass);
                crate::parallel::reclaim_allocator_pages();
                (Some(stripped), Some(sha), qm)
            }
            None => (None, None, None),
        };
    let sync_facts = audit.sync_prepass().map(|prepass| prepass.facts.clone());
    let sync_facts_sha256 = sync_facts
        .as_deref()
        .map(qcore_c_gateway::sync_run_facts::RunSyncFacts::digest)
        .transpose()?;
    let parity_context = |task: &ConfiguredTask<'_>,
                          expected_source: &Path|
     -> Result<crate::linker_parity::UnitParityContext, String> {
        let canonical = expected_source
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let relative = canonical
            .strip_prefix(audit.checkout())
            .map_err(|_| "source outside current checkout".to_owned())?;
        Ok(crate::linker_parity::UnitParityContext {
            library: task.library.to_owned(),
            file: crate::repository_path(relative),
            revision: audit.revision().to_owned(),
            compiler: compiler_identity.clone(),
            dependencies: audit.dependencies().clone(),
            source_profile_sha256: audit.source_profile_sha256().to_owned(),
            plugin_links_sha256: plugin_links_sha256.clone(),
            member_facts_sha256: member_facts_sha256.clone(),
            sync_facts_sha256: sync_facts_sha256.clone(),
        })
    };
    let total_tasks = tasks.len();
    let worker_jobs = safe_isolated_worker_jobs(route.jobs);
    // Card W45-REFUTED-CONTRACT-WITHDRAWAL, as the standard route runs it
    // (rule 110): phase one under the loaded contracts; when a body refutes
    // its declaration, every unit again under the refutation table, whose
    // digest joins every task digest.
    let run_phase = |contracts: &qcore_schemas::contract::ResourceContracts,
                     phase_digest: &str,
                     phase1_reuse: Option<(
        &[UnitFragmentManifest],
        &std::collections::BTreeSet<String>,
    )>|
     -> Result<
        (
            qcore_c_gateway::function_linker::LinkAuditReport,
            usize,
            Vec<UnitFragmentManifest>,
        ),
        String,
    > {
        let shared_contracts_file = if isolated_exe.is_some() {
            fs::create_dir_all(fragments_dir)
                .map_err(|error| format!("{}: {error}", fragments_dir.display()))?;
            let path = fragments_dir.join(format!(
                "run-contracts-{}{}.json",
                std::process::id(),
                if phase_digest.is_empty() {
                    ""
                } else {
                    "-refuted"
                }
            ));
            let bytes = serde_json::to_vec(contracts).map_err(|e| e.to_string())?;
            fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
            Some(path)
        } else {
            None
        };
        let _contracts_cleanup = FileCleanup(shared_contracts_file.clone());
        let shared_plugin_links = match (&isolated_exe, &plugin_links) {
            (Some(_), Some(links)) => {
                fs::create_dir_all(fragments_dir)
                    .map_err(|error| format!("{}: {error}", fragments_dir.display()))?;
                let path = fragments_dir.join(format!(
                    "run-contracts-{}{}-plugin-links.json",
                    std::process::id(),
                    if phase_digest.is_empty() {
                        ""
                    } else {
                        "-refuted"
                    }
                ));
                let bytes = links.to_worker_json_bytes()?;
                let digest = qcore_schemas::sha256_hex(&bytes);
                fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
                Some((path, digest))
            }
            _ => None,
        };
        let _plugin_links_cleanup =
            FileCleanup(shared_plugin_links.as_ref().map(|(path, _)| path.clone()));
        let shared_sync_facts_file = match (&isolated_exe, &sync_facts) {
            (Some(_), Some(facts)) => {
                fs::create_dir_all(fragments_dir)
                    .map_err(|error| format!("{}: {error}", fragments_dir.display()))?;
                let path = fragments_dir.join(format!(
                    "run-contracts-{}{}-sync-facts.json",
                    std::process::id(),
                    if phase_digest.is_empty() {
                        ""
                    } else {
                        "-refuted"
                    }
                ));
                let bytes = serde_json::to_vec(facts.as_ref()).map_err(|e| e.to_string())?;
                fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
                Some(path)
            }
            _ => None,
        };
        let _sync_facts_cleanup = FileCleanup(shared_sync_facts_file.clone());
        if verbose {
            let mode_label = if isolated_exe.is_some() {
                "isolated worker process(es)"
            } else {
                "in-process worker(s)"
            };
            eprintln!(
                "[function-linker] starting extraction of {total_tasks} unit(s) with {worker_jobs} {mode_label} into {}",
                fragments_dir.display()
            );
        }

        struct ExtractedUnit {
            label: String,
            manifest: UnitFragmentManifest,
            reused: bool,
            fragment_bytes: u64,
            elapsed_ms: u128,
            note: Option<String>,
        }

        let dispatch = task_dispatch(tasks);
        // Rule 110: a file the database configures twice is two units, as on the
        // standard route; the second and later configurations are labelled
        // `#1`, `#2`, ... in task order (one label was a duplicate in the plan).
        let labels =
            crate::linker_parity::distinct_labels(tasks.iter().map(|task| task_label(root, task)));
        let work_items: Vec<(usize, &ConfiguredTask<'_>, String)> = tasks
            .iter()
            .zip(labels)
            .enumerate()
            .map(|(idx, (task, label))| (idx, task, label))
            .collect();
        let req_seq = std::sync::atomic::AtomicU64::new(0);
        let live_done = std::sync::atomic::AtomicUsize::new(0);
        let mut manifests = Vec::with_capacity(total_tasks);
        let mut total_functions = 0usize;
        let mut total_bytes = 0u64;
        let mut reused_units = 0usize;

        run_ordered(
            work_items,
            worker_jobs,
            Some(dispatch),
            |(idx, task, label)| -> Result<ExtractedUnit, String> {
                let unit_started = Instant::now();
                if let Some((prev_manifests, affected_symbols)) = phase1_reuse
                    && let Some(prev) = prev_manifests.get(idx)
                    && prev.unit_identity.unit_label == label
                    && unit_unaffected_by_refutations(prev, affected_symbols)
                {
                    return Ok(ExtractedUnit {
                        label,
                        manifest: prev.clone(),
                        reused: true,
                        fragment_bytes: 0,
                        elapsed_ms: unit_started.elapsed().as_millis(),
                        note: None,
                    });
                }
                match task.input {
                    TaskInput::Configured(entry) => {
                        // Rule 110: what the standard route refuses before it
                        // analyses the unit, refused here with its reason.
                        let precondition = match &task.expected_source {
                            Err(error) => Some(error.clone()),
                            Ok(expected) => crate::linker_parity::unit_precondition(
                                audit.checkout(),
                                audit.revision(),
                                expected,
                                entry,
                                task.unresolved,
                            ),
                        };
                        let parity = match (&precondition, &task.expected_source) {
                            (None, Ok(expected)) => match parity_context(task, expected) {
                                Ok(parity) => Ok(parity),
                                Err(reason) => Err(reason),
                            },
                            (Some(reason), _) => Err(reason.clone()),
                            (None, Err(error)) => Err(error.clone()),
                        };
                        let parity = match parity {
                            Ok(parity) => parity,
                            Err(reason) => {
                                let manifest = UnitFragmentManifest {
                                    unit_identity: UnitIdentity {
                                        unit_label: label.clone(),
                                        source_path: entry.file.to_string_lossy().into_owned(),
                                        raw_source_sha256: String::new(),
                                        preprocessed_sha256: None,
                                        compile_task_sha256: String::new(),
                                        dialect: "C11".into(),
                                    },
                                    preprocessing_error: Some(reason.clone()),
                                    unit_contracts_digest: String::new(),
                                    functions: Vec::new(),
                                    unit_gate: None,
                                    member_facts: None,
                                    sync_facts: None,
                                    link_exports: BTreeMap::new(),
                                    caller_expectations: BTreeMap::new(),
                                    link_unit: Default::default(),
                                    unit_symbols: UnitSymbols::default(),
                                };
                                let id = store.write_manifest(&manifest)?;
                                let manifest = store.read_manifest(&id)?;
                                return Ok(ExtractedUnit {
                                    label,
                                    manifest,
                                    reused: false,
                                    fragment_bytes: 0,
                                    elapsed_ms: unit_started.elapsed().as_millis(),
                                    note: Some(format!(
                                        "refused before analysis ({reason}; Unknown)"
                                    )),
                                });
                            }
                        };
                        let gate_digest = crate::linker_parity::gate_digest(&parity);
                        let source = match fs::read_to_string(&entry.file) {
                            Ok(text) => text,
                            Err(error) => {
                                let manifest = UnitFragmentManifest {
                                    unit_identity: UnitIdentity {
                                        unit_label: label.clone(),
                                        source_path: entry.file.to_string_lossy().into_owned(),
                                        raw_source_sha256: String::new(),
                                        preprocessed_sha256: None,
                                        compile_task_sha256: String::new(),
                                        dialect: "C11".into(),
                                    },
                                    preprocessing_error: Some(format!(
                                        "{}: {error}",
                                        entry.file.display()
                                    )),
                                    unit_contracts_digest: String::new(),
                                    functions: Vec::new(),
                                    unit_gate: None,
                                    member_facts: None,
                                    sync_facts: None,
                                    link_exports: BTreeMap::new(),
                                    caller_expectations: BTreeMap::new(),
                                    link_unit: Default::default(),
                                    unit_symbols: UnitSymbols::default(),
                                };
                                let id = store.write_manifest(&manifest)?;
                                let manifest = store.read_manifest(&id)?;
                                return Ok(ExtractedUnit {
                                    label,
                                    manifest,
                                    reused: false,
                                    fragment_bytes: 0,
                                    elapsed_ms: unit_started.elapsed().as_millis(),
                                    note: Some(format!("read failed ({error})")),
                                });
                            }
                        };
                        let opts = compiler_options(entry)?;
                        let spelled = entry.file.to_string_lossy().into_owned();
                        let raw_sha256 = qcore_schemas::sha256_hex(source.as_bytes());
                        let task_digest = qcore_schemas::sha256_hex(
                            format!(
                                "{}\0{}\0{:?}\0{:?}\0{:?}\0{:?}\0{gate_digest}\0{phase_digest}\0{:?}",
                                spelled,
                                entry.directory.display(),
                                opts.dialect,
                                opts.include_paths,
                                opts.definitions,
                                opts.preprocessor_options,
                                qcore_c_gateway::legacy_c::unit_target(
                                    &opts.preprocessor_options
                                ),
                            )
                            .as_bytes(),
                        );
                        if let Some((_manifest_id, manifest)) = store.find_reusable_manifest(
                            &label,
                            &raw_sha256,
                            &task_digest,
                            contracts,
                        ) {
                            drop(source);
                            return Ok(ExtractedUnit {
                                label,
                                manifest,
                                reused: true,
                                fragment_bytes: 0,
                                elapsed_ms: unit_started.elapsed().as_millis(),
                                note: None,
                            });
                        }
                        // When invoked from `quirin-audit`, run each TU in its own
                        // isolated child process so the OS reclaims 100% of Clang &
                        // glibc arena memory immediately when the unit finishes.
                        if let Some(exe) = &isolated_exe {
                            drop(source);
                            let seq = req_seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let req_path = fragments_dir
                                .join(format!("tmp-req-{}-{seq}.json", std::process::id()));
                            let _req_cleanup = FileCleanup(Some(req_path.clone()));
                            let req = crate::link_audit::UnitExtractRequest {
                                unit_label: label.clone(),
                                file: entry.file.clone(),
                                directory: entry.directory.clone(),
                                command: entry.command.clone(),
                                task_digest: task_digest.clone(),
                                contracts_file: shared_contracts_file.clone(),
                                plugin_links_file: shared_plugin_links
                                    .as_ref()
                                    .map(|(path, _)| path.clone()),
                                worker_plugin_links_sha256: shared_plugin_links
                                    .as_ref()
                                    .map(|(_, digest)| digest.clone()),
                                sync_facts_file: shared_sync_facts_file.clone(),
                                parity: Some(parity),
                                member_facts_file: None,
                                worker_member_facts_qm_file: shared_member_facts_qm
                                    .as_ref()
                                    .map(|(path, _)| path.clone()),
                                worker_member_facts_qm_sha256: shared_member_facts_qm
                                    .as_ref()
                                    .map(|(_, digest)| digest.clone()),
                            };
                            fs::write(
                                &req_path,
                                serde_json::to_vec(&req).map_err(|e| e.to_string())?,
                            )
                            .map_err(|error| format!("{}: {error}", req_path.display()))?;
                            let output = std::process::Command::new(exe)
                                .arg("extract")
                                .arg("--out-dir")
                                .arg(fragments_dir)
                                .arg("--unit-request")
                                .arg(&req_path)
                                .output()
                                .map_err(|error| {
                                    format!("isolated worker spawn failed: {error}")
                                })?;
                            if !output.status.success() {
                                let reason = format!(
                                    "isolated worker failed ({}): {}",
                                    output.status,
                                    String::from_utf8_lossy(&output.stderr).trim()
                                );
                                let manifest = UnitFragmentManifest {
                                    unit_identity: UnitIdentity {
                                        unit_label: label.clone(),
                                        source_path: spelled,
                                        raw_source_sha256: raw_sha256,
                                        preprocessed_sha256: None,
                                        compile_task_sha256: task_digest,
                                        dialect: format!("{:?}", opts.dialect),
                                    },
                                    preprocessing_error: Some(reason.clone()),
                                    unit_contracts_digest: String::new(),
                                    functions: Vec::new(),
                                    unit_gate: None,
                                    member_facts: None,
                                    sync_facts: None,
                                    link_exports: BTreeMap::new(),
                                    caller_expectations: BTreeMap::new(),
                                    link_unit: Default::default(),
                                    unit_symbols: UnitSymbols::default(),
                                };
                                let id = store.write_manifest(&manifest)?;
                                let manifest = store.read_manifest(&id)?;
                                return Ok(ExtractedUnit {
                                    label,
                                    manifest,
                                    reused: false,
                                    fragment_bytes: 0,
                                    elapsed_ms: unit_started.elapsed().as_millis(),
                                    note: Some(reason),
                                });
                            }
                            let receipt: crate::link_audit::UnitExtractReceipt =
                                serde_json::from_slice(output.stdout.trim_ascii()).map_err(
                                    |error| format!("isolated worker receipt decode: {error}"),
                                )?;
                            let manifest_id = qcore_c_gateway::audit_ir_store::ObjectId::try_from(
                                receipt.manifest_id,
                            )?;
                            let manifest = store.read_manifest(&manifest_id)?;
                            if verbose {
                                let done = live_done
                                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                                    + 1;
                                eprintln!(
                                    "[function-linker] extract [{done}/{total_tasks}] {label}: {} function(s), {} binary .qc byte(s) ({} ms)",
                                    manifest.functions.len(),
                                    receipt.total_fragment_bytes,
                                    unit_started.elapsed().as_millis(),
                                );
                            }
                            return Ok(ExtractedUnit {
                                label,
                                manifest,
                                reused: false,
                                fragment_bytes: receipt.total_fragment_bytes,
                                elapsed_ms: unit_started.elapsed().as_millis(),
                                note: None,
                            });
                        }
                        drop(spelled);
                        let unit = C11TranslationUnit {
                            source: &source,
                            include_paths: opts.include_paths,
                            definitions: opts.definitions,
                            preprocessor_options: opts.preprocessor_options,
                            dialect: opts.dialect,
                            input: opts.input,
                            function_scope: LegacyFunctionScope::MainSourceDefinitions,
                        };
                        let receipt = crate::linker_parity::extract_gated(
                            &store,
                            entry,
                            &unit,
                            label.clone(),
                            task_digest,
                            contracts,
                            &parity,
                            plugin_links.clone(),
                            run_member_facts.clone(),
                            sync_facts.clone(),
                        )?;
                        drop(source);
                        let manifest = store.read_manifest(&receipt.manifest_id)?;
                        Ok(ExtractedUnit {
                            label,
                            manifest,
                            reused: false,
                            fragment_bytes: receipt.total_fragment_bytes,
                            elapsed_ms: unit_started.elapsed().as_millis(),
                            note: None,
                        })
                    }
                    TaskInput::Absent(file) => {
                        let manifest = UnitFragmentManifest {
                            unit_identity: UnitIdentity {
                                unit_label: label.clone(),
                                source_path: (*file).to_owned(),
                                raw_source_sha256: String::new(),
                                preprocessed_sha256: None,
                                compile_task_sha256: String::new(),
                                dialect: "C11".into(),
                            },
                            preprocessing_error: Some("absent from compile database".into()),
                            unit_contracts_digest: String::new(),
                            functions: Vec::new(),
                            unit_gate: None,
                            member_facts: None,
                            sync_facts: None,
                            link_exports: BTreeMap::new(),
                            caller_expectations: BTreeMap::new(),
                            link_unit: Default::default(),
                            unit_symbols: UnitSymbols::default(),
                        };
                        let id = store.write_manifest(&manifest)?;
                        let manifest = store.read_manifest(&id)?;
                        Ok(ExtractedUnit {
                            label,
                            manifest,
                            reused: false,
                            fragment_bytes: 0,
                            elapsed_ms: unit_started.elapsed().as_millis(),
                            note: Some("absent from compile database (Unknown)".into()),
                        })
                    }
                    TaskInput::NotLinked(file, reason) => {
                        let manifest = UnitFragmentManifest {
                            unit_identity: UnitIdentity {
                                unit_label: label.clone(),
                                source_path: (*file).to_owned(),
                                raw_source_sha256: String::new(),
                                preprocessed_sha256: None,
                                compile_task_sha256: String::new(),
                                dialect: "C11".into(),
                            },
                            preprocessing_error: Some((*reason).to_owned()),
                            unit_contracts_digest: String::new(),
                            functions: Vec::new(),
                            unit_gate: None,
                            member_facts: None,
                            sync_facts: None,
                            link_exports: BTreeMap::new(),
                            caller_expectations: BTreeMap::new(),
                            link_unit: Default::default(),
                            unit_symbols: UnitSymbols::default(),
                        };
                        let id = store.write_manifest(&manifest)?;
                        let manifest = store.read_manifest(&id)?;
                        Ok(ExtractedUnit {
                            label,
                            manifest,
                            reused: false,
                            fragment_bytes: 0,
                            elapsed_ms: unit_started.elapsed().as_millis(),
                            note: Some(format!("not linked ({reason})")),
                        })
                    }
                }
            },
            |outcome| {
                let extracted = outcome?;
                let fn_count = extracted.manifest.functions.len();
                total_functions += fn_count;
                total_bytes = total_bytes.saturating_add(extracted.fragment_bytes);
                if extracted.reused {
                    reused_units += 1;
                }
                if verbose
                    && (extracted.reused || extracted.note.is_some() || isolated_exe.is_none())
                {
                    let done = live_done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if let Some(note) = extracted.note {
                        eprintln!(
                            "[function-linker] extract [{done}/{total_tasks}] {}: {note}",
                            extracted.label
                        );
                    } else if extracted.reused {
                        eprintln!(
                            "[function-linker] extract [{done}/{total_tasks}] {}: reused binary .qc manifest ({fn_count} function(s), {} ms)",
                            extracted.label, extracted.elapsed_ms
                        );
                    } else {
                        eprintln!(
                            "[function-linker] extract [{done}/{total_tasks}] {}: {fn_count} function(s), {} binary .qc byte(s) ({} ms)",
                            extracted.label, extracted.fragment_bytes, extracted.elapsed_ms
                        );
                    }
                }
                manifests.push(extracted.manifest);
                Ok::<(), String>(())
            },
        )?;

        if verbose {
            eprintln!(
                "[function-linker] extraction complete: {} unit(s) ({reused_units} reused), {total_functions} function(s), {total_bytes} binary .qc byte(s) in {} ms",
                manifests.len(),
                started.elapsed().as_millis(),
            );
        }

        let unit_identities: Vec<(String, crate::cross_unit_links::ConfigurationIdentity)> = tasks
            .iter()
            .zip(crate::linker_parity::distinct_labels(
                tasks.iter().map(|task| task_label(root, task)),
            ))
            .filter_map(|(task, label)| match task.input {
                TaskInput::Configured(entry) => Some((
                    label,
                    crate::cross_unit_links::ConfigurationIdentity::of(entry),
                )),
                _ => None,
            })
            .collect();

        let link_started = Instant::now();
        let (premise, mut link_ctx) = if let Some(derived) = derived {
            let (premise, standing) = derived.to_function_linker_standing(&unit_identities);
            let ctx = qcore_c_gateway::function_linker::link_context_with_derived_standing(
                &manifests, standing,
            );
            (premise, ctx)
        } else if let Some((artifact_sha256, refusal_detail)) = link_refused_standing {
            let standing = qcore_c_gateway::fragment_link_standing::DerivedLinkStanding {
                artifact_sha256: artifact_sha256.clone(),
                artifact_verified: false,
                artifact_refusal: Some(refusal_detail.clone()),
                linked_units: std::collections::BTreeSet::new(),
                admitted_homes: BTreeMap::new(),
                symbol_refusals: BTreeMap::new(),
            };
            let ctx = qcore_c_gateway::function_linker::link_context_with_derived_standing(
                &manifests, standing,
            );
            (ExternalLinkPremise::default(), ctx)
        } else {
            let premise = match links {
                Some(map) => {
                    let mut homes = BTreeMap::new();
                    for symbol in map.requested() {
                        if let Some(home) = map.home_for(&symbol) {
                            homes.insert(symbol, home.to_owned());
                        }
                    }
                    ExternalLinkPremise {
                        premise: map.premise.clone(),
                        homes,
                    }
                }
                None => ExternalLinkPremise::default(),
            };
            let ctx = qcore_c_gateway::function_linker::link_context_from_manifests(
                &manifests,
                !premise.homes.is_empty(),
            );
            (premise, ctx)
        };
        if let Some(facts) = &run_member_facts
            && link_ctx.member_facts.is_none()
        {
            link_ctx.member_facts = Some(facts.clone());
            link_ctx.stage1_has_member_facts = true;
            link_ctx.member_facts_digest = member_facts_sha256.clone();
        }
        if let Some(facts) = &sync_facts {
            link_ctx.sync_facts = Some(facts.clone());
            link_ctx.stage1_has_sync_facts = true;
            link_ctx.sync_facts_digest = sync_facts_sha256.clone();
        }
        link_ctx.jobs = worker_jobs;
        // Phase 1 immediately discards its report and runs Phase 2 whenever
        // `refutation_table` is non-empty, so skip discarded Pass 2 surgical
        // relinking during Phase 1.
        link_ctx.skip_surgical_relink_on_refutation = phase1_reuse.is_none();
        if verbose {
            eprintln!(
                "[function-linker] planning and auditing SCCs from {} binary manifest(s) (member_facts={} sync_facts={})...",
                manifests.len(),
                link_ctx.member_facts.is_some(),
                link_ctx.sync_facts.is_some(),
            );
        }
        let report = qcore_c_gateway::function_linker::link_audit_with_context(
            &store, &manifests, contracts, &premise, &link_ctx, verbose,
        )?;
        if verbose {
            eprintln!(
                "[function-linker] link-audit complete in {} ms: verdict={:?} functions={} components={} cached_components={} peak_loaded_fragments={} total_loads={} relinked_components={} relinked_functions={} refuted={} cross_unit_link_refusals={}",
                link_started.elapsed().as_millis(),
                report.verdict,
                report.stats.function_count,
                report.stats.component_count,
                report.stats.cached_components,
                report.stats.peak_loaded_fragments,
                report.stats.total_fragment_loads,
                report.stats.relinked_components,
                report.stats.relinked_functions,
                report.refuted_contracts.len(),
                report.cross_unit_link_refusals.len(),
            );
        }
        Ok((report, reused_units, manifests))
    };
    let (mut report, mut reused_units, phase1_manifests) = run_phase(audit.contracts(), "", None)?;
    if !report.refutation_table.is_empty() {
        let table = std::mem::take(&mut report.refutation_table);
        drop(report);
        crate::parallel::reclaim_allocator_pages();
        let refuted = crate::refuted_contracts::with_table(audit.contracts(), &table);
        let digest = qcore_schemas::sha256_hex(
            &serde_json::to_vec(&table).map_err(|error| error.to_string())?,
        );
        // Fail-closed Phase 2 selective reuse: any unit whose complete Clang
        // function symbol tables never reference a refuted symbol (nor a
        // member-invoking declaration when a refuted symbol can flow through
        // `RunMemberFacts::named_functions`) has identical Phase 2 analysis
        // and reuses its Phase 1 manifest directly.
        let mut affected_symbols: std::collections::BTreeSet<String> =
            table.keys().cloned().collect();
        let callback_refuted = run_member_facts.as_deref().is_some_and(|facts| {
            let named = facts.named_functions();
            table.keys().any(|sym| named.contains(sym))
        });
        if callback_refuted {
            affected_symbols.extend(
                crate::callback_member_fold::member_declarations(audit.contracts()).into_keys(),
            );
        }
        let reusable_count = phase1_manifests
            .iter()
            .filter(|m| unit_unaffected_by_refutations(m, &affected_symbols))
            .count();
        println!(
            "function-linker: {} refuted declaration(s); re-extracting {}/{} affected unit(s) under the refutation table ({} unaffected reused; rule 110)",
            table.len(),
            phase1_manifests.len().saturating_sub(reusable_count),
            phase1_manifests.len(),
            reusable_count,
        );
        (report, reused_units, _) = run_phase(
            &refuted,
            &digest,
            Some((&phase1_manifests, &affected_symbols)),
        )?;
    }

    let default_report_path = fragments_dir.join("audit-result.json");
    let report_path = route.diagnostic_report.unwrap_or(&default_report_path);
    crate::function_audit::publish_step(
        &report,
        report_path,
        Some(reused_units),
        Some(crate::function_audit::ContractsSidecarInput {
            contracts_manifest_sha256: qcore_schemas::sha256_hex(
                route.contracts.manifest_text().as_bytes(),
            ),
            provider_selection: route.contracts.provider_record(),
            library_provider_selection: route.library_providers.map(|table| table.record()),
            plugin_checks: audit
                .assumptions()
                .get("plugin_checks")
                .filter(|section| section.is_object()),
        }),
        verbose,
    )?;
    Ok(false)
}

/// Cap concurrent isolated Clang+analyzer worker processes based on available
/// host memory (~2 GiB headroom per MainSourceDefinitions worker) so `--jobs 8`
/// on an 8 GiB Linux machine runs 3-4 workers cleanly without swap thrashing.
fn safe_isolated_worker_jobs(requested: usize) -> usize {
    let requested = requested.max(1);
    #[cfg(target_os = "linux")]
    {
        if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
            for line in meminfo.lines() {
                if let Some(rest) = line.strip_prefix("MemAvailable:")
                    && let Some(kb) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                {
                    let mib = kb / 1024;
                    let mem_cap = (mib / 2048).max(1) as usize;
                    return requested.min(mem_cap);
                }
            }
        }
    }
    requested
}

fn retained_bounds<'a>(
    tables: impl Iterator<Item = &'a std::collections::BTreeSet<String>>,
) -> std::collections::BTreeSet<String> {
    tables.flat_map(|table| table.iter().cloned()).collect()
}

/// Collect units for the `parallel-races` pass:
///
/// 1. Every configured selected task is kept unconditionally so a missing
///    selected unit still fails closed in `parallel_race_pass::run_for_entries`.
/// 2. Supplemental `.c` entries from the full `compile_commands.json` are
///    included so cross-TU plugin callbacks (e.g. `cb_worker_init`) resolve,
///    except entries whose file does not exist on disk (such as unbuilt
///    flex/bison generated sources like `cmt_decode_prometheus_lexer.c` when
///    `prepare --fb-windows-core` skips the native `clang-cl` build).
fn collect_parallel_entries(
    tasks: &[ConfiguredTask<'_>],
    entries: &[CompileEntry],
) -> (Vec<CompileEntry>, Vec<CompileEntry>, usize) {
    let mut seen = std::collections::BTreeSet::new();
    let mut required_entries: Vec<CompileEntry> = Vec::new();
    for task in tasks {
        if let TaskInput::Configured(entry) = task.input
            && seen.insert(entry.file.clone())
        {
            required_entries.push(entry.clone());
        }
    }
    let mut supplemental_entries: Vec<CompileEntry> = Vec::new();
    let mut skipped_missing = 0usize;
    for entry in entries {
        if entry.file.extension().and_then(|e| e.to_str()) == Some("c")
            && seen.insert(entry.file.clone())
        {
            if entry.file.exists() {
                supplemental_entries.push(entry.clone());
            } else {
                skipped_missing += 1;
            }
        }
    }
    (required_entries, supplemental_entries, skipped_missing)
}

/// Fail-closed check for Phase 2 refutation-table reuse: returns `true` only
/// when `manifest`'s Clang function symbol tables are complete across the unit
/// and no symbol in `affected_symbols` is defined, called, exported, expected,
/// or referenced anywhere in the unit. Any incomplete symbol table or
/// preprocessing error returns `false` (forces Phase 2 re-extraction).
fn unit_unaffected_by_refutations(
    manifest: &qcore_c_gateway::function_fragment::UnitFragmentManifest,
    affected_symbols: &std::collections::BTreeSet<String>,
) -> bool {
    use qcore_c_gateway::fragment_symbols::{SymbolKind, SymbolTable};

    if manifest.preprocessing_error.is_some() {
        return false;
    }
    if !manifest.unit_symbols.complete_for(SymbolKind::Function)
        || !manifest
            .unit_symbols
            .file_scope
            .complete_for(SymbolKind::Function)
    {
        return false;
    }
    let table_touches = |table: &SymbolTable| -> bool {
        !table.complete_for(SymbolKind::Function)
            || table
                .defined
                .iter()
                .filter_map(|d| d.symbol.linker_name())
                .any(|name| affected_symbols.contains(name))
            || table
                .undefined
                .iter()
                .filter_map(|u| u.symbol.linker_name())
                .any(|name| affected_symbols.contains(name))
    };
    if table_touches(&manifest.unit_symbols.file_scope) {
        return false;
    }
    if manifest
        .unit_symbols
        .defined
        .iter()
        .filter_map(|d| d.symbol.linker_name())
        .any(|name| affected_symbols.contains(name))
    {
        return false;
    }
    for (name, table) in &manifest.unit_symbols.unextracted {
        if affected_symbols.contains(name) || table_touches(table) {
            return false;
        }
    }
    for entry in &manifest.functions {
        if affected_symbols.contains(&entry.function)
            || entry
                .direct_callees
                .iter()
                .any(|callee| affected_symbols.contains(callee))
            || table_touches(&entry.symbols)
        {
            return false;
        }
    }
    if manifest
        .link_exports
        .keys()
        .any(|sym| affected_symbols.contains(sym))
    {
        return false;
    }
    for (caller, expectations) in &manifest.caller_expectations {
        if affected_symbols.contains(caller)
            || expectations
                .iter()
                .any(|exp| affected_symbols.contains(&exp.callee))
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_unaffected_by_refutations_reuses_disjoint_and_fails_closed_on_touch_or_open() {
        use qcore_c_gateway::audit_ir_store::ObjectId;
        use qcore_c_gateway::fragment_symbols::{
            Binding, DefinitionForm, Symbol, SymbolTable, UndefinedSymbol, UnitSymbols,
        };
        use qcore_c_gateway::function_fragment::{
            FunctionLinkage, FunctionManifestEntry, UnitFragmentManifest, UnitIdentity,
        };

        let read_table = || SymbolTable {
            defined: Vec::new(),
            undefined: Vec::new(),
            obligations: Vec::new(),
            open: Vec::new(),
        };
        let base_manifest = || UnitFragmentManifest {
            unit_identity: UnitIdentity {
                unit_label: "src/demo.c".into(),
                source_path: "src/demo.c".into(),
                raw_source_sha256: "a".repeat(64),
                preprocessed_sha256: Some("b".repeat(64)),
                compile_task_sha256: "c".repeat(64),
                dialect: "C11".into(),
            },
            preprocessing_error: None,
            unit_contracts_digest: "d".repeat(64),
            functions: vec![FunctionManifestEntry {
                source_observations: Vec::new(),
                function: "caller".into(),
                linkage: FunctionLinkage::External,
                definition_line: 1,
                direct_callees: vec!["safe_helper".into()],
                fragment_id: ObjectId::try_from("e".repeat(64)).unwrap(),
                has_cfg: true,
                symbols: read_table(),
            }],
            unit_gate: None,
            member_facts: None,
            sync_facts: None,
            link_exports: BTreeMap::new(),
            caller_expectations: BTreeMap::new(),
            link_unit: Default::default(),
            unit_symbols: UnitSymbols {
                defined: Vec::new(),
                unreached: 0,
                file_scope: read_table(),
                unextracted: Vec::new(),
                open: Vec::new(),
            },
        };

        let affected = std::collections::BTreeSet::from(["refuted_fn".to_owned()]);

        // Disjoint unit with complete symbol tables is safely reusable.
        let clean = base_manifest();
        assert!(unit_unaffected_by_refutations(&clean, &affected));

        // Direct callee hit forces re-extraction.
        let mut calls_refuted = base_manifest();
        calls_refuted.functions[0]
            .direct_callees
            .push("refuted_fn".into());
        assert!(!unit_unaffected_by_refutations(&calls_refuted, &affected));

        // Reference inside an unextracted header function forces re-extraction.
        let mut unextracted_hit = base_manifest();
        let mut unextracted_table = read_table();
        unextracted_table.undefined.push(UndefinedSymbol {
            symbol: Symbol::Function("refuted_fn".into()),
            binding: Binding::External,
            defined_in_unit: false,
            link_name: None,
            uses: Vec::new(),
        });
        unextracted_hit
            .unit_symbols
            .unextracted
            .push(("hdr_inline".into(), unextracted_table));
        assert!(!unit_unaffected_by_refutations(&unextracted_hit, &affected));

        // Default or unread/incomplete symbol table fails closed (forces re-extraction).
        let mut default_unread = base_manifest();
        default_unread.unit_symbols = UnitSymbols::default();
        assert!(!unit_unaffected_by_refutations(&default_unread, &affected));

        let mut unread = base_manifest();
        unread.unit_symbols = UnitSymbols::unread("Clang AST unavailable");
        assert!(!unit_unaffected_by_refutations(&unread, &affected));

        // Defined symbol hit forces re-extraction.
        let mut defines_refuted = base_manifest();
        defines_refuted.unit_symbols.defined.push(
            qcore_c_gateway::fragment_symbols::DefinedSymbol {
                symbol: Symbol::Function("refuted_fn".into()),
                binding: Binding::External,
                form: DefinitionForm::FunctionBody,
                line: 10,
                link_name: None,
                uses: Vec::new(),
            },
        );
        assert!(!unit_unaffected_by_refutations(&defines_refuted, &affected));
    }

    #[test]
    fn collect_parallel_entries_skips_missing_unselected_but_keeps_selected() {
        let dir =
            std::env::temp_dir().join(format!("qcore-parallel-entries-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let existing_extra = dir.join("plugin_extra.c");
        fs::write(&existing_extra, "int extra(void) { return 0; }\n").unwrap();
        let missing_selected = dir.join("missing_selected.c");
        let missing_generated = dir.join("cmt_decode_prometheus_lexer.c");
        let _ = fs::remove_file(&missing_selected);
        let _ = fs::remove_file(&missing_generated);

        let selected_entry = CompileEntry {
            directory: dir.clone(),
            file: missing_selected.clone(),
            command: String::new(),
        };
        let extra_existing_entry = CompileEntry {
            directory: dir.clone(),
            file: existing_extra.clone(),
            command: String::new(),
        };
        let extra_missing_entry = CompileEntry {
            directory: dir.clone(),
            file: missing_generated.clone(),
            command: String::new(),
        };
        let task = ConfiguredTask {
            group: 0,
            library: "fluent_bit",
            expected_source: Ok(missing_selected.clone()),
            input: TaskInput::Configured(&selected_entry),
            unresolved: None,
        };
        let (required, supplemental, skipped) = collect_parallel_entries(
            &[task],
            &[
                selected_entry.clone(),
                extra_existing_entry,
                extra_missing_entry,
            ],
        );
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(skipped, 1);
        let req_files: Vec<&Path> = required.iter().map(|e| e.file.as_path()).collect();
        let sup_files: Vec<&Path> = supplemental.iter().map(|e| e.file.as_path()).collect();
        assert_eq!(req_files, vec![missing_selected.as_path()]);
        assert_eq!(sup_files, vec![existing_extra.as_path()]);
    }
}
