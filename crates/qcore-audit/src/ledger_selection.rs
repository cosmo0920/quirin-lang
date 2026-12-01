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

//! Card **FB-LEDGER-ROUTE-WIRING** (gateway rule 92, amended): the opt-in
//! ledger property of the current route.
//!
//! [`LEDGER_SELECTION`] names the JSON-lines output. Unset, nothing here runs
//! and every artifact is byte-identical. Set, after the route's `finish` has
//! written every other artifact, each site of the profile's declared ledger
//! list ([`DECLARATIONS_FILE`] in the profile directory) is read by rule 92
//! ([`qcore_c_gateway::ledger_route`]) from every configuration of its unit
//! in the run's selection, with the getter bodies' units from the route's
//! compile database (the member pre-pass's precedent: the program, not the
//! selection). One row per site configuration carries the verdict contract;
//! nothing here reads or writes a custody, null or bounds row, so the
//! readings sit beside custody verdicts, never inside them.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use qcore_c_gateway::ledger_route::{
    DeclaredSite, LEDGER_PROPERTY, LedgerDeclarations, MODEL_VERSION, SiteOutcome, not_claimed,
    parse_declarations, premises, read_site, verdict,
};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, LegacyFunctionScope};
use serde_json::{Value, json};

use crate::compile_db::{CompileEntry, compiler_options};

/// The environment variable that selects the ledger property and names its
/// JSON-lines output.
pub const LEDGER_SELECTION: &str = "QCORE_LEDGER_PROPERTY";

/// The declared ledger list, in the source profile's directory.
pub const DECLARATIONS_FILE: &str = "ledgers.json";

/// One configuration's source, read and checked against the pinned revision.
struct Source {
    entry: CompileEntry,
    text: String,
    sha256: String,
}

/// Every configuration of `file` (relative to `root`) among `entries`, in
/// database order.
fn configurations<'a>(
    root: &Path,
    entries: &[&'a CompileEntry],
    file: &str,
    what: &str,
) -> Result<Vec<&'a CompileEntry>, String> {
    let wanted = root
        .join(file)
        .canonicalize()
        .map_err(|error| format!("{what} `{file}`: {error}"))?;
    Ok(entries
        .iter()
        .copied()
        .filter(|entry| entry.file.canonicalize().ok().as_deref() == Some(wanted.as_path()))
        .collect())
}

fn source(root: &Path, revision: &str, entry: &CompileEntry) -> Result<Source, String> {
    let bytes =
        fs::read(&entry.file).map_err(|error| format!("{}: {error}", entry.file.display()))?;
    crate::verify_pinned_bytes(root, revision, &entry.file, &bytes)
        .map_err(crate::report::UnitRefusal::into_reason)?;
    let sha256 = qcore_schemas::sha256_hex(&bytes);
    let text =
        String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8", entry.file.display()))?;
    Ok(Source {
        entry: entry.clone(),
        text,
        sha256,
    })
}

fn unit(source: &Source) -> Result<C11TranslationUnit<'_>, String> {
    let options = compiler_options(&source.entry)?;
    Ok(C11TranslationUnit {
        source: &source.text,
        include_paths: options.include_paths,
        definitions: options.definitions,
        preprocessor_options: options.preprocessor_options,
        dialect: options.dialect,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        input: options.input,
    })
}

/// One configuration of a site: its identity and its outcome.
struct ConfigurationReading {
    configuration: Value,
    raw_source_sha256: Option<String>,
    outcome: SiteOutcome,
}

/// Read one configuration of a site under every combination of its getter
/// bodies' configurations. Which configuration of a body unit is linked
/// beside the site is not decided here, so the reading is certified only when
/// every combination certifies it identically; otherwise the first refusal
/// (or the disagreement) is the outcome.
fn read_configuration(
    revision: &str,
    declarations: &LedgerDeclarations,
    site: &DeclaredSite,
    primary: &Source,
    bodies: &[Vec<Source>],
) -> SiteOutcome {
    let primary_unit = match unit(primary) {
        Ok(unit) => unit,
        Err(reason) => return SiteOutcome::Refused(reason),
    };
    let mut choice = vec![0usize; bodies.len()];
    let mut agreed: Option<SiteOutcome> = None;
    loop {
        let units = bodies
            .iter()
            .zip(&choice)
            .map(|(configurations, &at)| unit(&configurations[at]))
            .collect::<Result<Vec<_>, _>>();
        let outcome = match units {
            Ok(units) => {
                let refs = units.iter().collect::<Vec<_>>();
                read_site(declarations, site, &primary_unit, &refs, revision)
            }
            Err(reason) => SiteOutcome::Refused(reason),
        };
        if matches!(outcome, SiteOutcome::Refused(_)) {
            return outcome;
        }
        match &agreed {
            Some(previous) if *previous != outcome => {
                return SiteOutcome::Refused(
                    "rule 92: the reading differs across the getter bodies' configurations".into(),
                );
            }
            Some(_) => {}
            None => agreed = Some(outcome),
        }
        // The next combination, in odometer order.
        let mut position = 0;
        loop {
            if position == choice.len() {
                return agreed
                    .unwrap_or_else(|| SiteOutcome::Refused("rule 92: no reading taken".into()));
            }
            choice[position] += 1;
            if choice[position] < bodies[position].len() {
                break;
            }
            choice[position] = 0;
            position += 1;
        }
    }
}

/// Read every configuration of one site in the run's selection; a site with
/// none is one refused row.
fn read_site_configurations(
    root: &Path,
    revision: &str,
    declarations: &LedgerDeclarations,
    site: &DeclaredSite,
    selected: &[&CompileEntry],
    database: &[&CompileEntry],
) -> Vec<ConfigurationReading> {
    let refused = |reason: String| {
        vec![ConfigurationReading {
            configuration: Value::Null,
            raw_source_sha256: None,
            outcome: SiteOutcome::Refused(reason),
        }]
    };
    let primaries = match configurations(root, selected, &site.file, "ledger site unit") {
        Ok(found) if found.is_empty() => {
            return refused(format!(
                "ledger site unit `{}` has no configuration in the run's selection",
                site.file
            ));
        }
        Ok(found) => found,
        Err(reason) => return refused(reason),
    };
    let bodies = site
        .getter_bodies
        .iter()
        .map(|file| {
            let found = configurations(root, database, file, "getter body unit")?;
            if found.is_empty() {
                return Err(format!(
                    "getter body unit `{file}` has no configuration in the route's compile database"
                ));
            }
            found
                .into_iter()
                .map(|entry| source(root, revision, entry))
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>();
    primaries
        .into_iter()
        .map(|entry| {
            let configuration = json!({
                "directory": entry.directory,
                "command_sha256": qcore_schemas::sha256_hex(entry.command.as_bytes()),
            });
            match (source(root, revision, entry), &bodies) {
                (Ok(primary), Ok(bodies)) => ConfigurationReading {
                    configuration,
                    raw_source_sha256: Some(primary.sha256.clone()),
                    outcome: read_configuration(revision, declarations, site, &primary, bodies),
                },
                (Ok(primary), Err(reason)) => ConfigurationReading {
                    configuration,
                    raw_source_sha256: Some(primary.sha256),
                    outcome: SiteOutcome::Refused(reason.clone()),
                },
                (Err(reason), _) => ConfigurationReading {
                    configuration,
                    raw_source_sha256: None,
                    outcome: SiteOutcome::Refused(reason),
                },
            }
        })
        .collect()
}

/// Card FB-LEDGER-ROUTE-WIRING: when the run selected the ledger property,
/// read every declared site and write its rows (JSON lines) and their tally
/// beside them. `selected` is the run's selected configurations, `database`
/// the route's whole compile database.
pub fn write_selection(
    root: &Path,
    revision: &str,
    profile_directory: &Path,
    selected: &[&CompileEntry],
    database: &[CompileEntry],
) -> Result<(), String> {
    let Some(path) = std::env::var_os(LEDGER_SELECTION) else {
        return Ok(());
    };
    let path = PathBuf::from(path);
    let declarations_path = profile_directory.join(DECLARATIONS_FILE);
    let declared = fs::read(&declarations_path)
        .map_err(|error| format!("{}: {error}", declarations_path.display()))
        .and_then(|bytes| {
            let digest = qcore_schemas::sha256_hex(&bytes);
            String::from_utf8(bytes)
                .map_err(|_| format!("{}: not UTF-8", declarations_path.display()))
                .and_then(|text| parse_declarations(&text))
                .map(|declarations| (declarations, digest))
        });
    let database = database.iter().collect::<Vec<_>>();
    let mut lines = String::new();
    let mut verdicts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut certified = Vec::new();
    let mut refusals: BTreeMap<String, usize> = BTreeMap::new();
    let (declarations_sha256, refused) = match &declared {
        Ok((declarations, digest)) => {
            for site in &declarations.sites {
                for reading in read_site_configurations(
                    root,
                    revision,
                    declarations,
                    site,
                    selected,
                    &database,
                ) {
                    let row = row(site, &reading, revision, digest);
                    *verdicts.entry(verdict(&reading.outcome)).or_default() += 1;
                    match &reading.outcome {
                        SiteOutcome::Certified(_) => certified.push(format!(
                            "{}/{}:{} ({})",
                            site.library,
                            site.file,
                            site.function,
                            reading.configuration["command_sha256"]
                                .as_str()
                                .unwrap_or("")
                        )),
                        SiteOutcome::Refused(reason) => {
                            *refusals.entry(reason.clone()).or_default() += 1;
                        }
                    }
                    lines.push_str(&serde_json::to_string(&row).map_err(|e| e.to_string())?);
                    lines.push('\n');
                }
            }
            (Value::String(digest.clone()), Value::Null)
        }
        Err(error) => (Value::Null, Value::String(error.clone())),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(&path, lines).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    let sites = verdicts.values().sum::<usize>();
    println!(
        "ledger property: {sites} site configuration(s): {} Safe / {} Unknown{}",
        verdicts.get("Safe").copied().unwrap_or(0),
        verdicts.get("Unknown").copied().unwrap_or(0),
        refused
            .as_str()
            .map(|error| format!(" (declarations refused: {error})"))
            .unwrap_or_default()
    );
    let summary = json!({
        "schema_version": 1,
        "property": LEDGER_PROPERTY,
        "model_version": MODEL_VERSION,
        "scope": "gateway rule 92 over the profile's declared ledger sites: per declared function and configuration, the certified reading under its named premises (Safe) or the exact refusal (Unknown); recorded beside the custody, null and bounds rows, which it never reads or changes",
        "declarations": DECLARATIONS_FILE,
        "declarations_sha256": declarations_sha256,
        "declarations_refused": refused,
        "site_configurations": sites,
        "verdicts": verdicts,
        "certified": certified,
        "refused_by_reason": refusals,
    });
    let mut bytes = serde_json::to_vec_pretty(&summary).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    let summary_path = path.with_extension("summary.json");
    fs::write(&summary_path, bytes)
        .map_err(|e| format!("could not write {}: {e}", summary_path.display()))
}

/// One site configuration's published row, with the verdict contract's
/// seven fields.
fn row(
    site: &DeclaredSite,
    configuration: &ConfigurationReading,
    revision: &str,
    declarations_sha256: &str,
) -> Value {
    let outcome = &configuration.outcome;
    let (reading, refusal) = match outcome {
        SiteOutcome::Certified(reading) => (reading.clone(), Value::Null),
        SiteOutcome::Refused(reason) => (Value::Null, Value::String(reason.clone())),
    };
    json!({
        "library": site.library,
        "file": site.file,
        "function": site.function,
        "verdict": verdict(outcome),
        "artifact": {
            "source_revision": revision,
            "file": site.file,
            "function": site.function,
            "raw_source_sha256": configuration.raw_source_sha256,
            "configuration": configuration.configuration,
        },
        "property": LEDGER_PROPERTY,
        "reading_kind": site.reading,
        "ledger": site.ledger,
        "semantic_profile": "C11 typed source (route T) under rule 92's node admission and its operand-ordering reading, the unit's own compile configuration, LP64 premise (rule 11y)",
        "scope": "this one function, per path, conditional on the premises in `assumptions`; not a custody, conservation or whole-program claim",
        "bounds": {
            "path_budget": site.path_budget.unwrap_or(64),
            "loop": "one top-level safe list iteration as a region, nothing unrolled, no list length or termination assumed",
        },
        "assumptions": premises(site.reading),
        "not_claimed": not_claimed(site.reading),
        "evidence_version": {
            "model_version": MODEL_VERSION,
            "gateway": env!("CARGO_PKG_VERSION"),
            "declarations_sha256": declarations_sha256,
        },
        "reading": reading,
        "refusal": refusal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The profile's declared ledger list parses, and a path budget is
    /// declared only where rule 92's tests prove the enumeration exact:
    /// `flb_input_chunk_set_limits` at 525 paths
    /// (`set_limits_reads_whole_under_a_budget_and_matches_resume_vectors_row_for_row`).
    #[test]
    fn the_fluent_bit_declarations_parse_and_budget_only_set_limits() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../contract/profiles/fluent-bit/ledgers.json");
        assert!(path.ends_with(DECLARATIONS_FILE));
        let declarations = parse_declarations(&fs::read_to_string(path).unwrap()).unwrap();
        let budgeted = declarations
            .sites
            .iter()
            .filter_map(|site| {
                site.path_budget
                    .map(|paths| (site.function.as_str(), paths))
            })
            .collect::<Vec<_>>();
        assert_eq!(budgeted, [("flb_input_chunk_set_limits", 525)]);
        let functions = declarations
            .sites
            .iter()
            .map(|site| site.function.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            functions,
            [
                "flb_input_chunk_output_size_subtract",
                "input_chunk_output_size_add",
                "sb_append_chunk_to_segregated_backlog",
                "sb_remove_chunk_from_segregated_backlog",
                "flb_input_chunk_protect",
                "flb_input_chunk_set_limits",
            ]
        );
    }

    /// Unset, the property writes nothing and reads nothing.
    #[test]
    fn unselected_the_property_writes_nothing() {
        if std::env::var_os(LEDGER_SELECTION).is_some() {
            return;
        }
        let missing = Path::new("/nonexistent-ledger-profile");
        assert_eq!(write_selection(missing, "rev", missing, &[], &[]), Ok(()));
    }

    /// A refused row is Unknown and keeps the verdict contract.
    #[test]
    fn a_refused_row_is_unknown_and_carries_the_contract() {
        let declarations = parse_declarations(
            r#"{"schema":"quirin-ledger-declarations/1",
               "ledgers":[{"name":"l","field":"f","ledger_type":"unsigned long","maximum":"18446744073709551615"}],
               "sites":[{"library":"lib","file":"a.c","function":"g","reading":"transitions","ledger":"l","records":[],"sizeof_types":[]}]}"#,
        )
        .unwrap();
        let row = row(
            &declarations.sites[0],
            &ConfigurationReading {
                configuration: Value::Null,
                raw_source_sha256: None,
                outcome: SiteOutcome::Refused("why".into()),
            },
            "rev",
            "digest",
        );
        assert_eq!(row["verdict"], "Unknown");
        assert_eq!(row["refusal"], "why");
        assert!(row["reading"].is_null());
        for key in [
            "artifact",
            "property",
            "semantic_profile",
            "scope",
            "bounds",
            "assumptions",
            "evidence_version",
        ] {
            assert!(!row[key].is_null(), "{key}");
        }
        assert_eq!(
            row["assumptions"],
            json!([
                "P-LEDGER-EXCLUSIVE",
                "P-LEDGER-CALLEES",
                "P-LEDGER-ABI",
                "TB-28-faithful-clang-extraction"
            ])
        );
    }
}
