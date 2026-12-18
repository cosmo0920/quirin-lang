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

//! Card CONF-01 (tracker CONF-PROBE-MATRICES-GATED): the archived probe
//! matrices behind the observation cells of r0.3 rows R05, R06, R07, R09 and
//! W06, replayed as workspace tests through the real `quirin` binary (and, for
//! V06's i128 route, through `qcore-contract`'s public observation API, which
//! is what V06's out-of-workspace probe crate called).
//!
//! The rows live in
//! `docs/reports/conf-01-conf-probe-matrices-gated/probe-matrices.json`. Each
//! carries the outcome its frozen report recorded (`recorded`) and the outcome
//! the tree produces (`current`), pinned as exit status, stdout and every
//! diagnostic's file, line, column, code and message. A row whose current
//! outcome no longer reproduces the recorded one must name what moved it in
//! `drift`, and a row that still reproduces must not: the test refuses both
//! mismatches, so a moved probe is reported rather than silently re-pinned.
//!
//! Probe sources are copied with CRLF normalised to LF into a private
//! directory before each run, so a Windows checkout's line endings cannot move
//! a byte offset or a file-boundary span.
//!
//! `QUIRIN_CONF_PROBES_OBSERVE=<dir>` additionally writes every observed
//! outcome to `<dir>/<matrix>.json`; the report's
//! `scripts/build_probe_manifest.py --observed <dir>` reads them. Observation
//! never changes what the test asserts.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use qcore_compiler::verifier_plugin::envelope;
use qcore_compiler::{PluginEntrypoint, PluginManifest};
use qcore_contract::contract_observation::{ObservationVerdict, check_contract_observation};
use serde::{Deserialize, Serialize};

const MANIFEST: &str = "docs/reports/conf-01-conf-probe-matrices-gated/probe-matrices.json";

/// Every archived probe a row reads lies in one of these frozen directories.
/// Naming them here also lets `scripts/gate_scope.py` attribute an edit under
/// them to this test, which a path read from the manifest would not.
const PROBE_DIRS: [&str; 3] = [
    "docs/reports/remaining-v04/probes/",
    "docs/reports/remaining-v07/probes/",
    "docs/reports/remaining-d01/probes/",
];

#[derive(Deserialize)]
struct Manifest {
    schema: String,
    matrices: Vec<Matrix>,
}

#[derive(Deserialize)]
struct Matrix {
    id: String,
    rows: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    id: String,
    /// `cli` (default) or `observation`.
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    command: Vec<String>,
    #[serde(default)]
    files: Vec<FileSpec>,
    /// `empty` (V07's `plugins_empty.json`) or `enabled` (a verified and
    /// enabled `qcore.libevent` stand-in package).
    #[serde(default)]
    plugins: Option<String>,
    /// A host-dependent message tail: every diagnostic message is cut after
    /// the first occurrence of this marker.
    #[serde(default)]
    message_cut: Option<String>,
    /// For an `emit` row: the emitted line holding the literal's constant is
    /// the first line containing this marker.
    #[serde(default)]
    emitted_marker: Option<String>,
    #[serde(default)]
    predicate: Option<String>,
    #[serde(default)]
    facts: Option<BTreeMap<String, String>>,
    recorded: Recorded,
    current: Option<Current>,
    drift: Option<String>,
}

#[derive(Deserialize)]
struct FileSpec {
    name: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    prepend: Option<String>,
    /// Lines the replay added in front of this file; the recorded outcome is
    /// compared after subtracting them.
    #[serde(default)]
    line_offset: usize,
}

#[derive(Deserialize)]
struct Recorded {
    #[serde(default)]
    exit: Option<i32>,
    /// Complete diagnostic list as `stem:line:column: code: message`.
    #[serde(default)]
    diagnostics: Option<Vec<String>>,
    /// Only the first diagnostic's code was recorded.
    #[serde(default)]
    first_code: Option<String>,
    #[serde(default)]
    stdout: Option<String>,
    /// A fragment of the emitted line `emitted_marker` selects.
    #[serde(default)]
    emitted: Option<String>,
    #[serde(default)]
    outcome: Option<String>,
    #[serde(default)]
    message_fragment: Option<String>,
}

#[derive(Deserialize, Serialize, PartialEq, Debug, Clone)]
struct Diagnostic {
    file: String,
    line: usize,
    column: usize,
    code: String,
    message: String,
}

#[derive(Deserialize, Serialize, PartialEq, Debug, Clone, Default)]
struct Current {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exit: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stdout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    diagnostics: Option<Vec<Diagnostic>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    emitted: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn manifest() -> Manifest {
    let text = std::fs::read_to_string(root().join(MANIFEST)).expect("probe manifest is tracked");
    let manifest: Manifest = serde_json::from_str(&text).expect("probe manifest parses");
    assert_eq!(manifest.schema, "quirin-conformance-probes/1");
    manifest
}

fn stem(name: &str) -> &str {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    base.rsplit_once('.').map_or(base, |(stem, _)| stem)
}

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quirin-conf01-probes-{}-{label}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Parse `path:line:column: CODE: message` headers out of the CLI's stderr.
/// Every other line must be a source echo or a caret, so an I/O error or an
/// unexpected warning cannot pass as a diagnostic-free refusal.
fn diagnostics(stderr: &str) -> Result<Vec<Diagnostic>, String> {
    let mut found = Vec::new();
    let mut expect_echo = 0usize;
    for line in stderr.lines() {
        if let Some(diagnostic) = header(line) {
            found.push(diagnostic);
            expect_echo = 2;
        } else if expect_echo > 0 {
            expect_echo -= 1;
        } else {
            return Err(format!("unexpected stderr line {line:?} in {stderr:?}"));
        }
    }
    Ok(found)
}

fn header(line: &str) -> Option<Diagnostic> {
    // The code is `Q` and three digits; the path itself may contain `:`.
    let marker = line.find(": Q")?;
    let (location, rest) = line.split_at(marker);
    let rest = &rest[2..];
    let (code, message) = rest.split_once(": ")?;
    if code.len() != 4 || !code[1..].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut parts = location.rsplitn(3, ':');
    let column = parts.next()?.parse().ok()?;
    let line_number = parts.next()?.parse().ok()?;
    let path = parts.next()?;
    Some(Diagnostic {
        file: path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned(),
        line: line_number,
        column,
        code: code.to_owned(),
        message: message.to_owned(),
    })
}

/// A verified and enabled stand-in for V07's packaged `qcore.libevent`: the
/// first-party manifest, served as an executable package whose bytes carry
/// it, as `plugin_packages.rs` installs one. `check` and `emit` verify and
/// select it without launching it.
struct EnabledProvider {
    root: PathBuf,
    config: PathBuf,
}

impl EnabledProvider {
    fn new(matrix: &str) -> Self {
        let root = scratch(&format!("{matrix}-enabled-provider"));
        let package = root.join("package");
        std::fs::create_dir_all(&package).unwrap();
        let mut manifest: PluginManifest = qcore_compiler::first_party_manifests()
            .into_iter()
            .find(|manifest| manifest.plugin_id.as_str() == "qcore.libevent")
            .expect("the first-party qcore.libevent manifest is present");
        manifest.entrypoint = PluginEntrypoint::Executable {
            path: "provider".into(),
        };
        let mut template = manifest.clone();
        template.package_digest = "0".repeat(64);
        let bytes = envelope(&serde_json::to_string_pretty(&template).unwrap()).into_bytes();
        // Plain data, as `plugin_packages.rs` writes a stand-in it never
        // launches: verification reads these bytes; nothing executes them.
        std::fs::write(package.join("provider"), &bytes).unwrap();
        manifest.package_digest = qcore_compiler::verifier_plugin::sha256_hex(&bytes);
        std::fs::write(
            package.join("verifier-plugin.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let config = root.join("plugins.json");
        let enabled = Command::new(env!("CARGO_BIN_EXE_quirin"))
            .args(["plugins", "enable"])
            .arg(&package)
            .arg("--config")
            .arg(&config)
            .output()
            .unwrap();
        assert!(
            enabled.status.success(),
            "{}",
            String::from_utf8_lossy(&enabled.stderr)
        );
        Self { root, config }
    }
}

impl Drop for EnabledProvider {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn run_cli(matrix: &str, row: &Row, enabled: Option<&EnabledProvider>) -> Current {
    let dir = scratch(&format!("{matrix}-{}", row.id));
    let mut inputs = Vec::new();
    for file in &row.files {
        let original = match (&file.path, &file.text) {
            (Some(path), None) => {
                assert!(
                    PROBE_DIRS.iter().any(|dir| path.starts_with(dir)),
                    "{matrix} {}: {path} is outside the archived probe directories",
                    row.id
                );
                std::fs::read_to_string(root().join(path))
                    .unwrap_or_else(|error| panic!("{matrix} {}: {path}: {error}", row.id))
            }
            (None, Some(text)) => text.clone(),
            _ => panic!(
                "{matrix} {}: a file has exactly one of path and text",
                row.id
            ),
        };
        let text = format!(
            "{}{}",
            file.prepend.as_deref().unwrap_or(""),
            original.replace("\r\n", "\n")
        );
        let target = dir.join(&file.name);
        std::fs::write(&target, text).unwrap();
        inputs.push(target);
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_quirin"));
    let (subcommand, rest) = row.command.split_first().expect("a CLI row has a command");
    command.arg(subcommand);
    match row.plugins.as_deref() {
        None => {}
        Some("empty") => {
            let config = dir.join("plugins_empty.json");
            std::fs::write(
                &config,
                std::fs::read_to_string(
                    root().join("docs/reports/remaining-v07/probes/plugins_empty.json"),
                )
                .unwrap(),
            )
            .unwrap();
            command.arg("--plugins").arg(config);
        }
        Some("enabled") => {
            command
                .arg("--plugins")
                .arg(&enabled.expect("an enabled provider fixture").config);
        }
        Some(other) => panic!("unknown plugin selection {other}"),
    }
    command.args(rest);
    let emitted_path = dir.join("emitted.c");
    if subcommand == "emit" {
        command.arg("-o").arg(&emitted_path);
    }
    command.args(&inputs);
    let output = command.output().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    let mut parsed =
        diagnostics(&stderr).unwrap_or_else(|error| panic!("{matrix} {}: {error}", row.id));
    if let Some(cut) = &row.message_cut {
        for diagnostic in &mut parsed {
            if let Some(index) = diagnostic.message.find(cut.as_str()) {
                diagnostic.message.truncate(index + cut.len());
                diagnostic.message.push_str("<host-dependent>");
            }
        }
    }
    let exit = output.status.code().expect("quirin exits with a status");
    assert!(
        exit == 0 || !parsed.is_empty(),
        "{matrix} {}: a refusal must carry a diagnostic: {stderr}",
        row.id
    );
    let emitted = (subcommand == "emit" && exit == 0).then(|| {
        let marker = row
            .emitted_marker
            .as_deref()
            .expect("an emit row names its marker");
        std::fs::read_to_string(&emitted_path)
            .unwrap()
            .lines()
            .find(|line| line.contains(marker))
            .unwrap_or("")
            .trim()
            .to_owned()
    });
    let stdout = String::from_utf8(output.stdout).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Current {
        exit: Some(exit),
        stdout: Some(stdout.trim_end().to_owned()),
        diagnostics: Some(parsed),
        emitted,
        ..Current::default()
    }
}

fn run_observation(row: &Row) -> Current {
    let predicate = row
        .predicate
        .as_deref()
        .expect("an observation row has a predicate");
    let source =
        format!("extern fn observed() -> unit contract {{ ensures normal {predicate}; }};");
    let facts: BTreeMap<String, i128> = row
        .facts
        .as_ref()
        .expect("an observation row states its facts")
        .iter()
        .map(|(name, value)| (name.clone(), value.parse().expect("an i128 fact")))
        .collect();
    let (outcome, message) = match check_contract_observation(&source, "observed", &facts) {
        Ok(ObservationVerdict::Checked { .. }) => ("Checked", String::new()),
        Ok(ObservationVerdict::OutsidePreconditions { predicate }) => {
            ("Violation", format!("outside preconditions: {predicate}"))
        }
        Err(message) if message.contains("observed contract violation") => ("Violation", message),
        Err(message) => ("Rejected", message),
    };
    Current {
        outcome: Some(outcome.to_owned()),
        message: Some(message),
        ..Current::default()
    }
}

/// Whether the current outcome still reproduces what the frozen report
/// recorded, at the precision it recorded.
fn reproduces(row: &Row, current: &Current) -> bool {
    let recorded = &row.recorded;
    if let Some(exit) = recorded.exit
        && current.exit != Some(exit)
    {
        return false;
    }
    if let Some(expected) = &recorded.diagnostics {
        let offsets: BTreeMap<&str, usize> = row
            .files
            .iter()
            .map(|file| (stem(&file.name), file.line_offset))
            .collect();
        let projected: Vec<String> = current
            .diagnostics
            .iter()
            .flatten()
            .map(|d| {
                let shift = offsets.get(stem(&d.file)).copied().unwrap_or(0);
                format!(
                    "{}:{}:{}: {}: {}",
                    stem(&d.file),
                    d.line as i64 - shift as i64,
                    d.column,
                    d.code,
                    d.message
                )
            })
            .collect();
        if &projected != expected {
            return false;
        }
    }
    if let Some(code) = &recorded.first_code {
        let first = current
            .diagnostics
            .as_ref()
            .and_then(|list| list.first())
            .map(|d| d.code.as_str());
        if first != Some(code.as_str()) {
            return false;
        }
    }
    if let Some(stdout) = &recorded.stdout
        && current.stdout.as_deref() != Some(stdout.as_str())
    {
        return false;
    }
    if let Some(fragment) = &recorded.emitted
        && !current
            .emitted
            .as_deref()
            .is_some_and(|line| line.contains(fragment.as_str()))
    {
        return false;
    }
    if let Some(outcome) = &recorded.outcome
        && current.outcome.as_deref() != Some(outcome.as_str())
    {
        return false;
    }
    if let Some(fragment) = &recorded.message_fragment
        && !current
            .message
            .as_deref()
            .is_some_and(|message| message.contains(fragment.as_str()))
    {
        return false;
    }
    true
}

fn replay(matrix_id: &str, expected_rows: usize) {
    let manifest = manifest();
    let matrix = manifest
        .matrices
        .iter()
        .find(|matrix| matrix.id == matrix_id)
        .unwrap_or_else(|| panic!("matrix {matrix_id} is in the manifest"));
    assert_eq!(matrix.rows.len(), expected_rows, "{matrix_id} row count");
    let enabled = matrix
        .rows
        .iter()
        .any(|row| row.plugins.as_deref() == Some("enabled"))
        .then(|| EnabledProvider::new(matrix_id));
    let mut failures = Vec::new();
    let mut observed = Vec::new();
    for row in &matrix.rows {
        let current = match row.kind.as_deref() {
            None | Some("cli") => run_cli(matrix_id, row, enabled.as_ref()),
            Some("observation") => run_observation(row),
            Some(other) => panic!("{matrix_id} {}: unknown row kind {other}", row.id),
        };
        observed.push(serde_json::json!({ "id": row.id, "current": current }));
        match &row.current {
            Some(pinned) if pinned == &current => {}
            Some(pinned) => failures.push(format!(
                "{matrix_id} {}: pinned {pinned:?}\n    observed {current:?}",
                row.id
            )),
            None => failures.push(format!("{matrix_id} {}: no pinned outcome", row.id)),
        }
        let moved = !reproduces(row, &current);
        if moved != row.drift.is_some() {
            failures.push(format!(
                "{matrix_id} {}: the recorded outcome {} reproduced, but the row {} a drift attribution",
                row.id,
                if moved { "is not" } else { "is" },
                if row.drift.is_some() { "carries" } else { "lacks" }
            ));
        }
    }
    if let Some(dir) = std::env::var_os("QUIRIN_CONF_PROBES_OBSERVE") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            Path::new(&dir).join(format!("{matrix_id}.json")),
            serde_json::to_string_pretty(&observed).unwrap(),
        )
        .unwrap();
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// R05: card V04's 28-row axis-declaration matrix.
#[test]
fn v04_axis_declaration_matrix_replays() {
    replay("V04", 28);
}

/// R06: card V05's four source-level loop probes (sources reconstructed from
/// the report, which did not archive them).
#[test]
fn v05_source_loop_probes_replay() {
    replay("V05", 4);
}

/// R07: card V06's CLI literal rows (tables A, A2, A3 and C, and the two
/// hand-transcribed task-route emit checks).
#[test]
fn v06_signed_literal_cli_rows_replay() {
    replay("V06-CLI", 78);
}

/// R07: V06's task-route rows (table A3 and the task emit checks), which the
/// later `#import std.concurrency;` requirement now stops first, replayed with
/// that one line added.
#[test]
fn v06_import_adapted_task_rows_reach_their_recorded_property() {
    replay("V06-IMPORT", 28);
}

/// R07: card V06's i128 observation rows (table B), through the public API.
#[test]
fn v06_i128_observation_rows_replay() {
    replay("V06-OBS", 52);
}

/// R09: card V07's 41 CLI probes, verbatim.
#[test]
fn v07_unchecked_clause_and_binder_probes_replay() {
    replay("V07", 41);
}

/// R09: V07's probes that a later `#import std.concurrency;` requirement now
/// stops before their property, replayed with that one line added.
#[test]
fn v07_import_adapted_probes_reach_their_recorded_property() {
    replay("V07-IMPORT", 23);
}

/// W06: card D01's attribution replay.
#[test]
fn d01_attribution_replay() {
    replay("D01", 7);
}

/// The harness's own controls: a moved span is a move, an unchanged one is
/// not, a line the replay added is subtracted, and stderr that is not a
/// diagnostic (an I/O error, say) is refused rather than read as a refusal.
#[test]
fn the_replay_harness_detects_moves_and_refuses_stray_stderr() {
    let row: Row = serde_json::from_value(serde_json::json!({
        "id": "control",
        "command": ["check"],
        "files": [{ "name": "p.qr", "text": "", "line_offset": 1 }],
        "recorded": { "exit": 1, "diagnostics": ["p:4:1: Q016: unknown dimension `Missing`"] },
        "current": null,
        "drift": null
    }))
    .unwrap();
    let at = |line: usize| Current {
        exit: Some(1),
        diagnostics: Some(vec![Diagnostic {
            file: "p.qr".to_owned(),
            line,
            column: 1,
            code: "Q016".to_owned(),
            message: "unknown dimension `Missing`".to_owned(),
        }]),
        ..Current::default()
    };
    assert!(reproduces(&row, &at(5)), "one added line is subtracted");
    assert!(!reproduces(&row, &at(4)), "an unshifted span is a move");
    let mut wrong_code = at(5);
    wrong_code.diagnostics.as_mut().unwrap()[0].code = "Q020".to_owned();
    assert!(!reproduces(&row, &wrong_code), "a code change is a move");
    let mut accepted = at(5);
    accepted.exit = Some(0);
    assert!(!reproduces(&row, &accepted), "an exit change is a move");

    let parsed = diagnostics("C:\\dir\\p.qr:4:1: Q016: unknown dimension `Missing`\nquant axis bad : credit<Missing>;\n^\n").unwrap();
    assert_eq!(parsed, at(4).diagnostics.unwrap());
    assert!(diagnostics("/tmp/p.qr: No such file or directory (os error 2)\n").is_err());
}
