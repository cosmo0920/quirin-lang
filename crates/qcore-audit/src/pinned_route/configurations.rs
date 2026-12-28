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

//! Card CONF-07 (`CONF-PINNED-ROUTE-CONFIGURATION`): the pinned route chooses
//! among a unit's compile configurations only by a declaration.
//!
//! A CMake database records one command per (source, target) pair, so one C
//! file can carry several configurations (`fluent-bit-static` and
//! `fluent-bit-shared` differ by `-Dfluent_bit_shared_EXPORTS`). Before this
//! card the pinned route kept the first record of such a file, a silent choice
//! the configured routes refuse. Now a file with more than one distinct
//! configuration (working directory and complete command,
//! [`same_configuration`]) is analysed only under the one configuration its
//! declaration selects by object-output prefix
//! (`contract/profiles/<source-set>/pinned-configurations.json`); without a
//! declaration, or when the declaration selects none or several, the library
//! is refused. A file with one configuration keeps the records the selection
//! mode always kept. The decision is
//! `QCore.PinnedConfigurationSelection.decideConfiguration`, bound by
//! `tests/vectors/pinned_configuration_selection.vectors.json`.
//!
//! Card CONF-PINNED-ROUTE-CONFIGURATION-RECORD: the run publishes every
//! declaration a selection used, with the digest of the command it selected,
//! in its contracts sidecar ([`Declarations::record`], [`SECTION_KEY`]). A
//! unit analysed without such a record therefore had one configuration and no
//! declaration (`QCore.PinnedConfigurationSelection.unrecorded_selection_iff`).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use qcore_schemas::sha256_hex;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::compile_db::{CompileEntry, object_output_starts_with, same_configuration};
use crate::input_paths::locate;

/// The declaration file in the source-set profile directory.
pub(super) const DECLARATION_FILE: &str = "pinned-configurations.json";

/// The section of the contracts sidecar that lists the declarations used.
pub(super) const SECTION_KEY: &str = "declared_configurations";

/// How many distinct configurations the database records for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Distinct {
    One,
    Many,
}

/// What the file's declaration selects among its distinct configurations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Declaration {
    Absent,
    MatchesNone,
    MatchesOne,
    MatchesMany,
}

/// The route's decision for one file
/// (`QCore.PinnedConfigurationSelection.Decision`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    /// One configuration, no declaration: the records the mode kept.
    KeepOnly,
    /// The one configuration the declaration selects.
    KeepDeclared,
    /// Several configurations and no declaration.
    RefuseUndeclared,
    /// The declaration selects no configuration of the file.
    RefuseUnmatched,
    /// The declaration selects several configurations of the file.
    RefuseAmbiguous,
}

/// `QCore.PinnedConfigurationSelection.decideConfiguration`.
pub(super) fn decide(distinct: Distinct, declaration: Declaration) -> Decision {
    match (distinct, declaration) {
        (Distinct::One, Declaration::Absent) => Decision::KeepOnly,
        (Distinct::Many, Declaration::Absent) => Decision::RefuseUndeclared,
        (_, Declaration::MatchesNone) => Decision::RefuseUnmatched,
        (_, Declaration::MatchesOne) => Decision::KeepDeclared,
        (_, Declaration::MatchesMany) => Decision::RefuseAmbiguous,
    }
}

impl Decision {
    /// Whether the run's assumptions record the declaration behind this
    /// decision (`QCore.PinnedConfigurationSelection.Decision.records`).
    pub(super) fn records(self) -> bool {
        matches!(self, Self::KeepDeclared)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclarationFile {
    schema_version: u32,
    configurations: Vec<DeclaredConfiguration>,
}

/// One declared configuration: the file, relative to the checkout root, and
/// the object-output prefix of the record the route analyses, with the
/// reviewed reason for the choice.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclaredConfiguration {
    file: String,
    object_prefix: String,
    reason: String,
}

/// One loaded declaration.
struct Entry {
    /// The declared file, located.
    located: PathBuf,
    /// The declared file as the declaration spells it, relative to the
    /// checkout.
    file: String,
    object_prefix: String,
}

/// One use of a declaration: the library whose selection used it and the
/// configuration it selected there.
struct Use {
    declaration: usize,
    library: String,
    directory: PathBuf,
    command_sha256: String,
    configurations: usize,
}

/// The loaded declarations of one run and which of them a selection used.
pub(super) struct Declarations {
    source: PathBuf,
    source_sha256: Option<String>,
    entries: Vec<Entry>,
    used: BTreeSet<usize>,
    uses: Vec<Use>,
}

impl Declarations {
    /// No declaration: every multi-configuration file is refused.
    pub(super) fn none() -> Self {
        Self {
            source: PathBuf::new(),
            source_sha256: None,
            entries: Vec::new(),
            used: BTreeSet::new(),
            uses: Vec::new(),
        }
    }

    /// Load `profile_directory/pinned-configurations.json`; an absent file
    /// declares nothing, and a malformed one refuses the run.
    pub(super) fn load(profile_directory: &Path, root: &Path) -> Result<Self, String> {
        let source = profile_directory.join(DECLARATION_FILE);
        if !source.exists() {
            return Ok(Self::none());
        }
        let text = fs::read_to_string(&source)
            .map_err(|error| format!("could not read {}: {error}", source.display()))?;
        Self::parse(&text, &source, root)
    }

    fn parse(text: &str, source: &Path, root: &Path) -> Result<Self, String> {
        let invalid = |reason: String| format!("invalid {}: {reason}", source.display());
        let file: DeclarationFile =
            serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
        if file.schema_version != 1 {
            return Err(invalid(format!(
                "unsupported schema_version {}",
                file.schema_version
            )));
        }
        let mut entries = Vec::new();
        let mut files = BTreeSet::new();
        for declared in file.configurations {
            let relative = Path::new(&declared.file);
            if declared.file.is_empty()
                || relative.is_absolute()
                || relative
                    .components()
                    .any(|part| !matches!(part, std::path::Component::Normal(_)))
            {
                return Err(invalid(format!(
                    "`{}` is not a plain path relative to the checkout",
                    declared.file
                )));
            }
            if declared.object_prefix.trim().is_empty()
                || declared.object_prefix.starts_with('-')
                || declared.object_prefix.contains('$')
            {
                return Err(invalid(format!(
                    "the object prefix of `{}` must be a nonempty plain path fragment",
                    declared.file
                )));
            }
            if declared.reason.trim().is_empty() {
                return Err(invalid(format!(
                    "the declaration of `{}` states no reason",
                    declared.file
                )));
            }
            let located = locate(&root.join(relative)).path().to_path_buf();
            if !files.insert(located.clone()) {
                return Err(invalid(format!("`{}` is declared twice", declared.file)));
            }
            entries.push(Entry {
                located,
                file: declared.file,
                object_prefix: declared.object_prefix,
            });
        }
        Ok(Self {
            source: source.to_path_buf(),
            source_sha256: Some(sha256_hex(text.as_bytes())),
            entries,
            used: BTreeSet::new(),
            uses: Vec::new(),
        })
    }

    /// Refuse a declaration no selected file used: a stale declaration is
    /// never silently ignored.
    pub(super) fn refuse_unused(&self) -> Result<(), String> {
        match (0..self.entries.len()).find(|index| !self.used.contains(index)) {
            None => Ok(()),
            Some(index) => Err(format!(
                "{} declares a configuration of {}, which no selected library selects",
                self.source.display(),
                self.entries[index].located.display()
            )),
        }
    }

    /// One console line per declaration a selection used, in declaration
    /// order, so a run's log names the configuration it analysed.
    pub(super) fn used_lines(&self) -> Vec<String> {
        self.used
            .iter()
            .map(|&index| {
                let entry = &self.entries[index];
                format!(
                    "declared configuration: {} analysed as its `{}` record",
                    entry.located.display(),
                    entry.object_prefix
                )
            })
            .collect()
    }

    /// The [`SECTION_KEY`] section of the run's assumptions: every use of a
    /// declaration, in planning order. A declaration without a recorded use is
    /// refused here too, so a published section never omits one.
    pub(super) fn record(&self) -> Result<Value, String> {
        for (index, entry) in self.entries.iter().enumerate() {
            if !self.uses.iter().any(|used| used.declaration == index) {
                return Err(format!(
                    "{} declares a configuration of {}, which the run's assumptions do not record",
                    self.source.display(),
                    entry.located.display()
                ));
            }
        }
        let used = self
            .uses
            .iter()
            .map(|used| {
                let entry = &self.entries[used.declaration];
                json!({
                    "library": used.library,
                    "file": entry.file,
                    "object_prefix": entry.object_prefix,
                    "recorded_configurations": used.configurations,
                    "directory": used.directory,
                    "command_sha256": used.command_sha256,
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({
            "meaning": "each compile configuration this run chose by declaration: the file, the object-output prefix its declaration names, how many distinct configurations the compile database records for it, and the working directory and SHA-256 of the complete command of the record analysed; every other analysed unit has one recorded configuration and no declaration; provenance of the choice, not a claim about the configurations not analysed",
            "declaration_file_sha256": self.source_sha256,
            "used": used,
        }))
    }

    /// Settle the configurations of one library's selected records, in their
    /// order. Every record of a file with one configuration and no
    /// declaration is kept as the selection mode kept it; a declared file
    /// keeps the one record of its declared configuration.
    pub(super) fn settle(
        &mut self,
        library: &str,
        selected: Vec<CompileEntry>,
    ) -> Result<Vec<CompileEntry>, String> {
        let mut files = Vec::<PathBuf>::new();
        for entry in &selected {
            if !files.contains(&entry.file) {
                files.push(entry.file.clone());
            }
        }
        let mut declared = Vec::<(PathBuf, Option<CompileEntry>)>::new();
        for file in files {
            let records = selected
                .iter()
                .filter(|entry| entry.file == file)
                .collect::<Vec<_>>();
            let mut configurations = Vec::<&CompileEntry>::new();
            for record in records {
                if !configurations
                    .iter()
                    .any(|kept| same_configuration(kept, record))
                {
                    configurations.push(record);
                }
            }
            let distinct = if configurations.len() > 1 {
                Distinct::Many
            } else {
                Distinct::One
            };
            let located = locate(&file).path().to_path_buf();
            let declaration = self
                .entries
                .iter()
                .position(|entry| entry.located == located);
            let (state, matched) = match declaration {
                None => (Declaration::Absent, Vec::new()),
                Some(index) => {
                    self.used.insert(index);
                    let prefix = &self.entries[index].object_prefix;
                    let mut matched = Vec::new();
                    for configuration in &configurations {
                        if object_output_starts_with(configuration, prefix)? {
                            matched.push(*configuration);
                        }
                    }
                    let state = match matched.len() {
                        0 => Declaration::MatchesNone,
                        1 => Declaration::MatchesOne,
                        _ => Declaration::MatchesMany,
                    };
                    (state, matched)
                }
            };
            let decision = decide(distinct, state);
            if decision.records()
                && let (Some(declaration), [chosen]) = (declaration, matched.as_slice())
            {
                self.uses.push(Use {
                    declaration,
                    library: library.to_owned(),
                    directory: chosen.directory.clone(),
                    command_sha256: sha256_hex(chosen.command.as_bytes()),
                    configurations: configurations.len(),
                });
            }
            match decision {
                Decision::KeepOnly => {}
                Decision::KeepDeclared => declared.push((file, Some(matched[0].clone()))),
                Decision::RefuseUndeclared => {
                    return Err(format!(
                        "conflicting compilation commands for {}: the {library} selection records {} distinct configurations; the pinned route analyses one only by a declared configuration ({DECLARATION_FILE})",
                        file.display(),
                        configurations.len()
                    ));
                }
                Decision::RefuseUnmatched => {
                    return Err(format!(
                        "the declared configuration of {} selects none of its {} configuration(s) in the {library} selection",
                        file.display(),
                        configurations.len()
                    ));
                }
                Decision::RefuseAmbiguous => {
                    return Err(format!(
                        "the declared configuration of {} selects {} of its configurations in the {library} selection; the pinned route will not choose one",
                        file.display(),
                        matched.len()
                    ));
                }
            }
        }
        // A declared file keeps exactly its declared record, at the position
        // of the file's first record.
        let mut settled = Vec::with_capacity(selected.len());
        for entry in selected {
            match declared.iter_mut().find(|(file, _)| *file == entry.file) {
                None => settled.push(entry),
                Some((_, record)) => {
                    if let Some(record) = record.take() {
                        settled.push(record);
                    }
                }
            }
        }
        Ok(settled)
    }
}

#[cfg(test)]
// The path tests are unix-only; their helpers are unused elsewhere.
#[cfg_attr(not(unix), allow(dead_code))]
mod tests {
    use super::*;

    fn entry(directory: &str, file: &str, target: &str) -> CompileEntry {
        CompileEntry {
            directory: PathBuf::from(directory),
            command: format!("clang -c {file} -o CMakeFiles/{target}.dir/unit.c.o"),
            file: PathBuf::from(file),
        }
    }

    fn declarations(text: &str) -> Result<Declarations, String> {
        Declarations::parse(
            text,
            Path::new("pinned-configurations.json"),
            Path::new("/r"),
        )
    }

    fn one_declaration(prefix: &str) -> Declarations {
        declarations(&format!(
            r#"{{"schema_version": 1, "configurations": [{{"file": "src/a.c", "object_prefix": "{prefix}", "reason": "the reviewed target"}}]}}"#
        ))
        .unwrap()
    }

    fn targets(settled: &[CompileEntry]) -> Vec<String> {
        settled.iter().map(|entry| entry.command.clone()).collect()
    }

    /// Single-source decision-vector binding for
    /// `QCore.PinnedConfigurationSelection.decideConfiguration`.
    #[test]
    fn pinned_configuration_decision_vectors_hold() {
        let vf = crate::linker_parity::decision_vectors::VectorFile::from_json(include_str!(
            "../../tests/vectors/pinned_configuration_selection.vectors.json"
        ));
        let mut harness = vf.harness();
        harness.assert_table(
            "decide_configuration",
            |row| {
                let distinct = match row.str("distinct") {
                    "one" => Distinct::One,
                    "many" => Distinct::Many,
                    other => panic!("unknown Distinct `{other}`"),
                };
                let declaration = match row.str("declaration") {
                    "absent" => Declaration::Absent,
                    "matchesNone" => Declaration::MatchesNone,
                    "matchesOne" => Declaration::MatchesOne,
                    "matchesMany" => Declaration::MatchesMany,
                    other => panic!("unknown Declaration `{other}`"),
                };
                match decide(distinct, declaration) {
                    Decision::KeepOnly => "keepOnly",
                    Decision::KeepDeclared => "keepDeclared",
                    Decision::RefuseUndeclared => "refuseUndeclared",
                    Decision::RefuseUnmatched => "refuseUnmatched",
                    Decision::RefuseAmbiguous => "refuseAmbiguous",
                }
            },
            |row| row.expected_str(),
        );
        harness.assert_table(
            "records_declaration",
            |row| {
                let distinct = match row.str("distinct") {
                    "one" => Distinct::One,
                    "many" => Distinct::Many,
                    other => panic!("unknown Distinct `{other}`"),
                };
                let declaration = match row.str("declaration") {
                    "absent" => Declaration::Absent,
                    "matchesNone" => Declaration::MatchesNone,
                    "matchesOne" => Declaration::MatchesOne,
                    "matchesMany" => Declaration::MatchesMany,
                    other => panic!("unknown Declaration `{other}`"),
                };
                decide(distinct, declaration).records()
            },
            |row| row.expected_bool(),
        );
        harness.finish();
    }

    #[cfg(unix)]
    #[test]
    fn an_undeclared_multi_configuration_file_is_refused_in_either_order() {
        let static_record = entry("/r/build", "/r/src/a.c", "lib-static");
        let shared_record = entry("/r/build", "/r/src/a.c", "lib-shared");
        for selected in [
            vec![static_record.clone(), shared_record.clone()],
            vec![shared_record.clone(), static_record.clone()],
        ] {
            let error = Declarations::none().settle("lib", selected).unwrap_err();
            assert!(
                error.starts_with("conflicting compilation commands for /r/src/a.c"),
                "{error}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_declaration_selects_its_configuration_whatever_the_database_order() {
        let static_record = entry("/r/build", "/r/src/a.c", "lib-static");
        let shared_record = entry("/r/build", "/r/src/a.c", "lib-shared");
        let other = entry("/r/build", "/r/src/b.c", "lib-static");
        for selected in [
            vec![static_record.clone(), other.clone(), shared_record.clone()],
            vec![shared_record.clone(), other.clone(), static_record.clone()],
        ] {
            let mut declared = one_declaration("CMakeFiles/lib-static.dir/");
            let settled = declared.settle("lib", selected).unwrap();
            assert_eq!(
                targets(&settled),
                targets(&[static_record.clone(), other.clone()])
            );
            declared.refuse_unused().unwrap();
        }
    }

    /// Card CONF-PINNED-ROUTE-CONFIGURATION-RECORD: the record names the file,
    /// the prefix and the digest of the command analysed, whatever the
    /// database order, and one use per library that selects the file.
    #[cfg(unix)]
    #[test]
    fn a_used_declaration_is_recorded_with_the_command_it_selected() {
        let static_record = entry("/r/build", "/r/src/a.c", "lib-static");
        let shared_record = entry("/r/build", "/r/src/a.c", "lib-shared");
        let other = entry("/r/build", "/r/src/b.c", "lib-static");
        for selected in [
            vec![static_record.clone(), other.clone(), shared_record.clone()],
            vec![shared_record.clone(), other.clone(), static_record.clone()],
        ] {
            let mut declared = one_declaration("CMakeFiles/lib-static.dir/");
            let settled = declared.settle("lib", selected).unwrap();
            let kept = settled
                .iter()
                .find(|record| record.file == static_record.file)
                .unwrap();
            // A second selection of the file, here with one configuration.
            declared
                .settle("again", vec![static_record.clone()])
                .unwrap();
            let record = declared.record().unwrap();
            let row = |library: &str, configurations: usize| {
                json!({
                    "library": library,
                    "file": "src/a.c",
                    "object_prefix": "CMakeFiles/lib-static.dir/",
                    "recorded_configurations": configurations,
                    "directory": "/r/build",
                    "command_sha256": sha256_hex(kept.command.as_bytes()),
                })
            };
            assert_eq!(record["used"], json!([row("lib", 2), row("again", 1)]));
            assert_eq!(
                record["declaration_file_sha256"].as_str().unwrap().len(),
                64
            );
            assert_ne!(
                record["used"][0]["command_sha256"],
                sha256_hex(shared_record.command.as_bytes())
            );
        }
    }

    /// An unused declaration, and one whose selection was refused, never
    /// yields a section that omits it; a run without declarations says so.
    #[cfg(unix)]
    #[test]
    fn a_declaration_without_a_recorded_use_has_no_section() {
        let error = one_declaration("CMakeFiles/lib-static.dir/")
            .record()
            .unwrap_err();
        assert!(error.contains("do not record"), "{error}");
        let mut mismatching = one_declaration("CMakeFiles/other.dir/");
        mismatching
            .settle("lib", vec![entry("/r/build", "/r/src/a.c", "lib-static")])
            .unwrap_err();
        assert!(mismatching.record().is_err());
        let none = Declarations::none().record().unwrap();
        assert_eq!(none["used"], json!([]));
        assert_eq!(none["declaration_file_sha256"], Value::Null);
    }

    #[cfg(unix)]
    #[test]
    fn a_declaration_selecting_none_or_several_is_refused() {
        let static_record = entry("/r/build", "/r/src/a.c", "lib-static");
        let shared_record = entry("/r/build", "/r/src/a.c", "lib-shared");
        let both = vec![static_record.clone(), shared_record];
        let error = one_declaration("CMakeFiles/other.dir/")
            .settle("lib", both.clone())
            .unwrap_err();
        assert!(error.contains("selects none"), "{error}");
        let error = one_declaration("CMakeFiles/lib-")
            .settle("lib", both)
            .unwrap_err();
        assert!(error.contains("selects 2"), "{error}");
        // A stale declaration on a single-configuration file refuses too.
        let error = one_declaration("CMakeFiles/other.dir/")
            .settle("lib", vec![static_record])
            .unwrap_err();
        assert!(error.contains("selects none"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn single_configuration_records_are_kept_as_the_mode_kept_them() {
        let record = entry("/r/build", "/r/src/a.c", "lib-static");
        let other = entry("/r/build", "/r/src/b.c", "lib-static");
        let selected = vec![record.clone(), other.clone(), record.clone()];
        let settled = Declarations::none()
            .settle("lib", selected.clone())
            .unwrap();
        assert_eq!(targets(&settled), targets(&selected));
    }

    #[cfg(unix)]
    #[test]
    fn an_unused_or_malformed_declaration_is_refused() {
        let declared = one_declaration("CMakeFiles/lib-static.dir/");
        assert!(declared.used_lines().is_empty());
        assert!(
            declared
                .refuse_unused()
                .unwrap_err()
                .contains("no selected library selects")
        );
        for text in [
            r#"{"schema_version": 2, "configurations": []}"#,
            r#"{"schema_version": 1, "configurations": [{"file": "../a.c", "object_prefix": "x/", "reason": "r"}]}"#,
            r#"{"schema_version": 1, "configurations": [{"file": "a.c", "object_prefix": "-o", "reason": "r"}]}"#,
            r#"{"schema_version": 1, "configurations": [{"file": "a.c", "object_prefix": "x/", "reason": " "}]}"#,
            r#"{"schema_version": 1, "configurations": [{"file": "a.c", "object_prefix": "x/", "reason": "r"}, {"file": "a.c", "object_prefix": "y/", "reason": "r"}]}"#,
            r#"{"schema_version": 1, "configurations": [], "extra": 1}"#,
        ] {
            assert!(declarations(text).is_err(), "{text}");
        }
    }
}
