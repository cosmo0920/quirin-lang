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

//! Card W45-AUDIT-CHECKPOINTS: `quirin-audit current --checkpoint-dir` end to
//! end on a two-library fixture — one complete `.qo` per compile configuration,
//! a report byte-identical to the whole run's at every job count, resume, streaming
//! composition with its refusals, and the YAML/TOML decomposition round trip.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use qcore_audit::checkpoint::{
    Checkpoint, CheckpointReader, PrepassCheckpoint, TextFormat, decompose, parse_text,
};
use qcore_contract::profile_loader::sha256_hex;
use serde_json::json;

static NEXT: AtomicUsize = AtomicUsize::new(0);
static CLANG: OnceLock<Result<PathBuf, String>> = OnceLock::new();

fn clang() -> Option<PathBuf> {
    match CLANG.get_or_init(|| {
        qcore_c_gateway::clang_command().map(|command| PathBuf::from(command.get_program()))
    }) {
        Ok(path) => Some(path.clone()),
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent checkpoint test: {reason}");
            None
        }
    }
}

const HEAP: &str = "module contract;\n\
extern fn alloc() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn dispose(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n";

/// Two libraries' units; some leak on one path, one is data only, so the
/// groups have distinct verdicts and diagnostics to fold.
fn units() -> Vec<(String, String)> {
    let mut units = Vec::new();
    for (library, count) in [("alpha", 3), ("beta", 2)] {
        for index in 0..count {
            units.push((
                format!("{library}/{library}_{index}.c"),
                format!(
                    "unsigned char *alloc(void);\nvoid dispose(unsigned char *p);\n\
                     void {library}_{index}(int c) {{ unsigned char *p = alloc(); if (c > {index}) dispose(p); }}\n\
                     void {library}_{index}_ok(void) {{ unsigned char *p = alloc(); dispose(p); }}\n"
                ),
            ));
        }
    }
    units.push(("beta/data.c".to_owned(), "int beta_table[4];\n".to_owned()));
    units
}

fn git(directory: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

struct Fixture(PathBuf);

impl Fixture {
    fn new(driver: &Path) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-checkpoint-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let checkout = root.join("checkout");
        for (path, text) in units() {
            let path = checkout.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fs::write(checkout.join("alpha/unrecorded.c"), "int unrecorded;\n").unwrap();
        git(&checkout, &["init", "--quiet"]);
        git(&checkout, &["add", "alpha", "beta"]);
        git(
            &checkout,
            &[
                "-c",
                "user.name=Checkpoint Fixture",
                "-c",
                "user.email=checkpoint@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "Checkpoint fixture",
            ],
        );
        let commit = String::from_utf8(
            Command::new("git")
                .current_dir(&checkout)
                .args(["rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_owned();
        fs::create_dir_all(root.join("contracts")).unwrap();
        fs::write(root.join("contracts/heap.qcore"), HEAP).unwrap();
        fs::write(
            root.join("contracts.json"),
            json!({"schema_version": 1, "modules": ["contracts/heap.qcore"]}).to_string(),
        )
        .unwrap();
        let library = |name: &str| {
            json!({
                "pin":"sample", "source_roots":[{"root": name, "selection":"top_level"}],
                "audited_files": units().iter().filter(|(path, _)| path.starts_with(name)).map(|(path, text)| json!({"path": path, "sha256": sha256_hex(text.as_bytes())})).collect::<Vec<_>>(),
                "source_witnesses":[], "permitted_mechanisms":[], "operation_summaries":{},
                "api_dispositions":{}, "accepted_builds":[], "required_evidence":[], "typed_import":null,
                "callback_summaries":{}, "boolean_field_models":[], "provider":null,
            })
        };
        let profile = root.join("profiles/sample");
        fs::create_dir_all(&profile).unwrap();
        fs::write(profile.join("profile.json"), json!({
            "schema_version":1, "source_set":"sample",
            "pins":{"sample":{"git_commit":commit,"clean_paths":[],"description":"checkpoint fixture"}},
            "libraries":{"alpha": library("alpha"), "beta": library("beta")},
            "resource_contract_manifest": "../../contracts.json",
            "provider_manifests":[],
        }).to_string()).unwrap();
        fs::write(
            profile.join("audit.json"),
            json!({"schema_version":1,"libraries":[
                {"library":"alpha","label":null},
                {"library":"beta","label":"beta-group"},
            ]})
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join("compile_commands.json"),
            json!(
                units()
                    .iter()
                    .map(|(path, _)| json!({
                        "directory": checkout, "file": path,
                        "arguments": [driver, "-std=c11", "-c", path, "-o", path.replace(".c", ".o")],
                    }))
                    .collect::<Vec<_>>()
            )
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join("selection.json"),
            json!({"schema_version": 1, "name": "picked", "groups": [
                {"library": "alpha", "files": ["alpha/alpha_0.c", "alpha/unrecorded.c"]},
                {"library": "beta", "label": "beta-picked", "files": ["beta/beta_1.c"]},
            ]})
            .to_string(),
        )
        .unwrap();
        Self(root)
    }

    fn run(&self, out: &str, extra: &[&str]) -> Output {
        self.run_with(out, extra, None)
    }

    /// Card CG16-BOUNDS-TRANSPORT-AND-CHUNKIO-NEIGHBOURS: [`Self::run`] with
    /// the bounds property selected (its rows written to `bounds`) or not.
    fn run_with(&self, out: &str, extra: &[&str], bounds: Option<&Path>) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_quirin-audit"));
        match bounds {
            Some(rows) => command.env("QCORE_BOUNDS_PROPERTY", rows),
            None => command.env_remove("QCORE_BOUNDS_PROPERTY"),
        };
        command
            .current_dir(&self.0)
            .args([
                "current",
                "--checkout",
                "checkout",
                "--profile-directory",
                "profiles/sample",
                "--compile-database",
                "compile_commands.json",
                "--report",
                &format!("{out}/report.json"),
                "--monkey-source-report",
                &format!("{out}/monkey-source.json"),
            ])
            .args(extra)
            .output()
            .unwrap()
    }

    fn dump(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-dump-checkpoint"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn checkpoint(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&self.0)
            .arg("checkpoint")
            .args(args)
            .output()
            .unwrap()
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }

    fn outputs(&self, out: &str) -> Vec<Vec<u8>> {
        [
            "report.json",
            "report.components.json",
            "report.contracts.json",
            "report.chunk-contracts.json",
            "report.source-effects.json",
            "monkey-source.json",
        ]
        .iter()
        .map(|name| fs::read(self.0.join(out).join(name)).unwrap())
        .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn succeeded(output: &Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn refused(output: &Output, expected: &str) {
    assert!(
        !output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(expected),
        "expected `{expected}` in:\n{stderr}"
    );
}

/// The console without the measured `preparation:` line.
fn console(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.starts_with("preparation:"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn content(path: &Path) -> String {
    CheckpointReader::open(path)
        .unwrap()
        .content_sha256()
        .unwrap()
}

fn checkpoint_paths(fixture: &Fixture, directory: &str) -> Vec<PathBuf> {
    let record: serde_json::Value = serde_json::from_slice(
        &fs::read(fixture.path(&format!("{directory}/checkpoint-run.json"))).unwrap(),
    )
    .unwrap();
    record["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| {
            fixture.path(&format!(
                "{directory}/{}.qo",
                group["group"].as_str().unwrap()
            ))
        })
        .collect()
}

fn checkpoint_for(fixture: &Fixture, directory: &str, file: &str) -> PathBuf {
    checkpoint_paths(fixture, directory)
        .into_iter()
        .find(|path| {
            let checkpoint = Checkpoint::from_bytes(&fs::read(path).unwrap()).unwrap();
            checkpoint.identity.group.units[0].file == file
        })
        .unwrap()
}

#[test]
fn per_configuration_checkpoints_match_whole_and_resume_independently() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang);
    let whole = fixture.run("whole", &["--jobs", "1"]);
    succeeded(&whole);
    let one = fixture.run("one", &["--jobs", "1", "--checkpoint-dir", "qo-1"]);
    succeeded(&one);
    let four = fixture.run("four", &["--jobs", "4", "--checkpoint-dir", "qo-4"]);
    succeeded(&four);
    assert_eq!(fixture.outputs("one"), fixture.outputs("whole"));
    assert_eq!(fixture.outputs("four"), fixture.outputs("whole"));
    assert_eq!(console(&one), console(&whole));
    assert_eq!(console(&four), console(&whole));
    let paths = checkpoint_paths(&fixture, "qo-1");
    assert_eq!(paths.len(), 6);
    for (left, right) in paths.iter().zip(checkpoint_paths(&fixture, "qo-4")) {
        let checkpoint = Checkpoint::from_bytes(&fs::read(left).unwrap()).unwrap();
        assert_eq!(checkpoint.identity.group.units.len(), 1);
        assert_eq!(checkpoint.preparation.units.len(), 1);
        assert_eq!(checkpoint.lowering.units.len(), 1);
        assert_eq!(checkpoint.verdicts.units.len(), 1);
        assert_eq!(checkpoint.certificates.units.len(), 1);
        assert_eq!(content(left), content(&right));
        succeeded(&fixture.checkpoint(&["verify", left.to_str().unwrap()]));
    }
    let sample_path = paths[0].to_str().unwrap();
    let summary = fixture.dump(&[sample_path]);
    succeeded(&summary);
    let summary: serde_json::Value = serde_json::from_slice(&summary.stdout).unwrap();
    // Card MEMBER-PREPASS-OTHER-ROUTES: schema 5 carries the run's member facts;
    // card FL-02: schema 6 carries the bounds selection; card
    // RETENTION-HOLD-RUN-SECTION: schema 7 carries held retentions; card
    // CHECKPOINT-COMPOSITION-OMITS-PRODUCTS: schema 8 carries component
    // provenance and S3 lifetime-protocol fold evidence.
    assert_eq!(summary["schema_version"], 8);
    assert_eq!(summary["units"].as_array().unwrap().len(), 1);
    let full = fixture.dump(&["--full", sample_path]);
    succeeded(&full);
    let full: serde_json::Value = serde_json::from_slice(&full.stdout).unwrap();
    let verdicts = fixture.dump(&["--section", "verdicts", sample_path]);
    succeeded(&verdicts);
    let verdicts: serde_json::Value = serde_json::from_slice(&verdicts.stdout).unwrap();
    assert_eq!(verdicts, full["verdicts"]);
    let checkpoint = Checkpoint::from_bytes(&fs::read(&paths[0]).unwrap()).unwrap();
    assert_eq!(
        full["result"],
        serde_json::to_value(&checkpoint.result).unwrap()
    );
    let alpha = checkpoint_for(&fixture, "qo-1", "alpha/alpha_0.c");
    let unchanged = fs::read(&alpha).unwrap();
    let again = fixture.run(
        "again",
        &["--jobs", "2", "--checkpoint-dir", "qo-1", "--resume"],
    );
    succeeded(&again);
    assert_eq!(fixture.outputs("again"), fixture.outputs("whole"));
    assert_eq!(fs::read(&alpha).unwrap(), unchanged);
    assert_eq!(
        String::from_utf8_lossy(&again.stderr)
            .matches("reused (identity equal)")
            .count(),
        6
    );
    fs::write(
        fixture.path("checkout/beta/beta_1.c"),
        "void beta_1(void) {}\n",
    )
    .unwrap();
    let changed = fixture.run(
        "changed",
        &["--jobs", "2", "--checkpoint-dir", "qo-1", "--resume"],
    );
    succeeded(&changed);
    let stderr = String::from_utf8_lossy(&changed.stderr);
    assert_eq!(
        stderr.matches("reused (identity equal)").count(),
        5,
        "{stderr}"
    );
    assert!(stderr.contains("compile configuration differs"), "{stderr}");
    succeeded(&fixture.run("changed-whole", &["--jobs", "2"]));
    assert_eq!(fixture.outputs("changed"), fixture.outputs("changed-whole"));
    let mut tampered = fs::read(&alpha).unwrap();
    *tampered.last_mut().unwrap() ^= 1;
    fs::write(&alpha, tampered).unwrap();
    let repaired = fixture.run(
        "repaired",
        &["--jobs", "2", "--checkpoint-dir", "qo-1", "--resume"],
    );
    succeeded(&repaired);
    assert!(String::from_utf8_lossy(&repaired.stderr).contains("checkpoint refused:"));
    assert_eq!(
        fixture.outputs("repaired"),
        fixture.outputs("changed-whole")
    );
}

#[test]
fn compose_requires_every_distinct_checkpoint_and_round_trips_text() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang);
    succeeded(&fixture.run("whole", &["--jobs", "2"]));
    succeeded(&fixture.run("ck", &["--jobs", "2", "--checkpoint-dir", "qo"]));
    let paths = checkpoint_paths(&fixture, "qo");
    let mut args = vec!["compose"];
    for path in paths.iter().rev() {
        args.push(path.to_str().unwrap());
    }
    args.extend([
        "--report",
        "composed/report.json",
        "--monkey-source-report",
        "composed/monkey-source.json",
    ]);
    let composed = fixture.checkpoint(&args);
    succeeded(&composed);
    assert_eq!(fixture.outputs("composed"), fixture.outputs("whole"));
    let whole = fixture.run("whole-console", &["--jobs", "2"]);
    succeeded(&whole);
    assert_eq!(console(&composed), console(&whole));
    let mut missing = vec!["compose"];
    missing.extend(paths[..paths.len() - 1].iter().map(|p| p.to_str().unwrap()));
    refused(&fixture.checkpoint(&missing), "missing:");
    let mut duplicate = vec!["compose", paths[0].to_str().unwrap()];
    duplicate.extend(paths.iter().map(|p| p.to_str().unwrap()));
    refused(&fixture.checkpoint(&duplicate), "given twice");
    fs::write(fixture.path("contracts/heap.qcore"), format!("{HEAP}\n")).unwrap();
    succeeded(&fixture.run("other", &["--jobs", "2", "--checkpoint-dir", "qo-other"]));
    let mut mixed = paths
        .iter()
        .map(|p| p.to_str().unwrap())
        .collect::<Vec<_>>();
    let other = checkpoint_paths(&fixture, "qo-other");
    mixed[1] = other[1].to_str().unwrap();
    mixed.insert(0, "compose");
    refused(&fixture.checkpoint(&mixed), "disagree on the contract set");
    let bytes = fs::read(&paths[0]).unwrap();
    fs::write(fixture.path("truncated.qo"), &bytes[..bytes.len() - 5]).unwrap();
    refused(
        &fixture.checkpoint(&["verify", "truncated.qo"]),
        "truncated",
    );
    let mut corrupt = paths
        .iter()
        .map(|p| p.to_str().unwrap())
        .collect::<Vec<_>>();
    corrupt[0] = "truncated.qo";
    corrupt.insert(0, "compose");
    refused(&fixture.checkpoint(&corrupt), "truncated");
    for format in [TextFormat::Yaml, TextFormat::Toml] {
        let checkpoint = Checkpoint::from_bytes(&bytes).unwrap();
        let text = decompose(&checkpoint, format).unwrap();
        assert_eq!(
            parse_text(&text, format).unwrap().to_bytes().unwrap(),
            bytes
        );
    }
}

/// Card W47-REVIEW-HOLD-CONCRETE-REASON: a held row's concrete review reasons
/// are part of the row, so per-unit checkpoints and their composition publish
/// them exactly as the whole run does, and a `Pending` row never loses them.
#[test]
fn a_held_rows_concrete_reasons_survive_checkpoints_and_composition() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang);
    let held = HEAP
        .replace(
            "requires resource_contract_v1;\n",
            "requires resource_contract_v1;\nrequires resource_revision(flexible);\n",
        )
        .replace(
            "ensures normal resource_released(p, nonnull);",
            "ensures normal resource_review_pending(resource_released(p, nonnull), \
             \"released only on success\", rewrite_before_acceptance);",
        );
    assert_ne!(held, HEAP);
    fs::write(fixture.path("contracts/heap.qcore"), &held).unwrap();
    succeeded(&fixture.run("whole", &["--jobs", "2"]));
    succeeded(&fixture.run("ck", &["--jobs", "2", "--checkpoint-dir", "qo"]));
    assert_eq!(fixture.outputs("ck"), fixture.outputs("whole"));
    let mut args = vec!["compose".to_owned()];
    args.extend(
        checkpoint_paths(&fixture, "qo")
            .iter()
            .map(|path| path.to_str().unwrap().to_owned()),
    );
    args.extend(
        [
            "--report",
            "composed/report.json",
            "--monkey-source-report",
            "composed/monkey-source.json",
        ]
        .map(str::to_owned),
    );
    let composed = fixture.checkpoint(&args.iter().map(String::as_str).collect::<Vec<_>>());
    succeeded(&composed);
    assert_eq!(fixture.outputs("composed"), fixture.outputs("whole"));
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.path("composed/report.json")).unwrap()).unwrap();
    let expected = json!([{
        "declaration": "dispose",
        "module": "contracts/heap.qcore",
        "scope": "clause",
        "clause": "ensures normal resource_released(p, nonnull)",
        "reason": "released only on success",
        "owner": null,
        "category": "must-be-rewritten-before-acceptance",
        "reason_code": "awaiting-human-review",
    }]);
    let (mut holding, mut pending) = (0, 0);
    for unit in report["units"].as_array().unwrap() {
        for function in unit["functions"].as_array().into_iter().flatten() {
            let holds = function["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|diagnostic| {
                    diagnostic["description"]
                        .as_str()
                        .is_some_and(|text| text.starts_with("call to `dispose` whose declared"))
                });
            if holds {
                holding += 1;
                let mut published = function["review_holds"].clone();
                // The module key is the path the run loaded it from.
                assert!(
                    published[0]["module"]
                        .as_str()
                        .unwrap()
                        .ends_with("contracts/heap.qcore"),
                    "{function}"
                );
                published[0]["module"] = json!("contracts/heap.qcore");
                assert_eq!(published, expected, "{function}");
                pending += usize::from(function["status"] == "Pending");
            } else {
                assert!(function.get("review_holds").is_none(), "{function}");
            }
        }
    }
    assert!(holding > 0 && pending > 0, "{holding} {pending}");
    let sidecar: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.path("composed/report.contracts.json")).unwrap())
            .unwrap();
    let section = &sidecar["pending_human_review"];
    assert_eq!(section["rewrite_markers"], 1);
    assert_eq!(
        section["entries"][0]["category"],
        "must-be-rewritten-before-acceptance"
    );
    assert!(console(&composed).contains("1 marker(s) must be rewritten before acceptance"));
    assert_eq!(sidecar["held_retentions"]["held_retentions"], 0);
}

#[test]
fn held_retentions_compose_across_checkpoints_like_held_calls() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang);
    let contracts = format!(
        "{HEAP}\n\
extern fn keep(state: ptr<mut, u8>, src: ptr<const, u8>) -> i32\n\
contract {{\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_borrowed(state);\n\
    ensures normal resource_borrowed(src);\n\
    ensures normal resource_retained_by(src, state);\n\
    ensures normal resource_return_none();\n\
}};\n"
    );
    fs::write(fixture.path("contracts/heap.qcore"), &contracts).unwrap();
    let checkout = fixture.path("checkout");
    let mut updated_digests = std::collections::BTreeMap::new();
    for (unit, name) in [("alpha/alpha_0.c", "hold_a"), ("beta/beta_0.c", "hold_b")] {
        let path = checkout.join(unit);
        let mut src = fs::read_to_string(&path).unwrap();
        src.push_str(&format!(
            "\nint keep(void *state, const void *src);\n\
             int {name}(void *state, const void *src) {{ return keep(state, src); }}\n"
        ));
        updated_digests.insert(unit, sha256_hex(src.as_bytes()));
        fs::write(&path, src).unwrap();
    }
    git(&checkout, &["add", "alpha/alpha_0.c", "beta/beta_0.c"]);
    git(
        &checkout,
        &[
            "-c",
            "user.name=Checkpoint Fixture",
            "-c",
            "user.email=checkpoint@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "add held retentions",
        ],
    );
    let commit = String::from_utf8(
        Command::new("git")
            .current_dir(&checkout)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_owned();
    let profile_path = fixture.path("profiles/sample/profile.json");
    let mut profile: serde_json::Value =
        serde_json::from_slice(&fs::read(&profile_path).unwrap()).unwrap();
    profile["pins"]["sample"]["git_commit"] = json!(commit);
    for library in ["alpha", "beta"] {
        for entry in profile["libraries"][library]["audited_files"]
            .as_array_mut()
            .unwrap()
        {
            if let Some(digest) = entry["path"]
                .as_str()
                .and_then(|path| updated_digests.get(path))
            {
                entry["sha256"] = json!(digest);
            }
        }
    }
    fs::write(&profile_path, profile.to_string()).unwrap();

    let whole = fixture.run("whole", &["--jobs", "2"]);
    succeeded(&whole);
    succeeded(&fixture.run("ck", &["--jobs", "2", "--checkpoint-dir", "qo"]));
    assert_eq!(fixture.outputs("ck"), fixture.outputs("whole"));
    let mut args = vec!["compose".to_owned()];
    args.extend(
        checkpoint_paths(&fixture, "qo")
            .iter()
            .map(|path| path.to_str().unwrap().to_owned()),
    );
    args.extend(
        [
            "--report",
            "composed/report.json",
            "--monkey-source-report",
            "composed/monkey-source.json",
        ]
        .map(str::to_owned),
    );
    let composed = fixture.checkpoint(&args.iter().map(String::as_str).collect::<Vec<_>>());
    succeeded(&composed);
    assert_eq!(fixture.outputs("composed"), fixture.outputs("whole"));
    let sidecar: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.path("composed/report.contracts.json")).unwrap())
            .unwrap();
    let retentions = &sidecar["held_retentions"];
    assert_eq!(retentions["reason_code"], "retention-undecided");
    assert_eq!(retentions["held_retentions"], 1);
    assert_eq!(retentions["held_functions"], 2);
    assert_eq!(retentions["held_call_sites"], 2);
    assert_eq!(retentions["entries"][0]["declaration"], "keep");
    assert_eq!(retentions["entries"][0]["retained"], "src");
    assert_eq!(retentions["entries"][0]["holder"], "state");
    assert!(console(&composed).contains(
        "held retentions: 1 retention(s); 2 function(s) and 2 call site(s) held Pending \
         (retention-undecided)"
    ));
}

#[test]
fn multiple_configurations_of_one_source_get_distinct_complete_files() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang);
    let db = fixture.path("compile_commands.json");
    let mut entries: serde_json::Value = serde_json::from_slice(&fs::read(&db).unwrap()).unwrap();
    let mut second = entries[0].clone();
    second["arguments"]
        .as_array_mut()
        .unwrap()
        .insert(2, json!("-DSECOND_CONFIGURATION=1"));
    entries.as_array_mut().unwrap().insert(1, second);
    fs::write(&db, serde_json::to_vec(&entries).unwrap()).unwrap();
    succeeded(&fixture.run("whole", &["--jobs", "2"]));
    succeeded(&fixture.run("ck", &["--jobs", "2", "--checkpoint-dir", "qo"]));
    assert_eq!(fixture.outputs("ck"), fixture.outputs("whole"));
    let paths = checkpoint_paths(&fixture, "qo");
    assert_eq!(paths.len(), 7);
    let same_source = paths
        .iter()
        .filter(|path| {
            Checkpoint::from_bytes(&fs::read(path).unwrap())
                .unwrap()
                .identity
                .group
                .units[0]
                .file
                == "alpha/alpha_0.c"
        })
        .collect::<Vec<_>>();
    assert_eq!(same_source.len(), 2);
    assert_ne!(same_source[0], same_source[1]);
    assert_ne!(content(same_source[0]), content(same_source[1]));
    let resumed = fixture.run(
        "resumed",
        &["--jobs", "2", "--checkpoint-dir", "qo", "--resume"],
    );
    succeeded(&resumed);
    assert_eq!(
        String::from_utf8_lossy(&resumed.stderr)
            .matches("reused (identity equal)")
            .count(),
        7
    );
    assert_eq!(fixture.outputs("resumed"), fixture.outputs("whole"));
}

#[test]
fn a_re_pin_invalidates_every_unit_checkpoint() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang);
    succeeded(&fixture.run("before", &["--jobs", "2", "--checkpoint-dir", "qo"]));
    let alpha = checkpoint_for(&fixture, "qo", "alpha/alpha_0.c");
    let before = Checkpoint::from_bytes(&fs::read(&alpha).unwrap()).unwrap();
    assert!(before.identity.run.contracts.locks.is_empty());
    let pinned = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .current_dir(&fixture.0)
        .args(["pin", "--source-root", "checkout", "--modules", "contracts"])
        .output()
        .unwrap();
    succeeded(&pinned);
    let after = fixture.run(
        "after",
        &["--jobs", "2", "--checkpoint-dir", "qo", "--resume"],
    );
    succeeded(&after);
    let stderr = String::from_utf8_lossy(&after.stderr);
    assert_eq!(
        stderr.matches("recomputed (contract set differs)").count(),
        6,
        "{stderr}"
    );
    let now = Checkpoint::from_bytes(&fs::read(&alpha).unwrap()).unwrap();
    assert_eq!(now.identity.run.contracts.locks.len(), 1);
    assert_ne!(
        now.identity.run.contracts.pin_evaluation_sha256,
        before.identity.run.contracts.pin_evaluation_sha256
    );
    succeeded(&fixture.run("after-whole", &["--jobs", "2"]));
    assert_eq!(fixture.outputs("after"), fixture.outputs("after-whole"));
    assert_ne!(fixture.outputs("after"), fixture.outputs("before"));
    refused(
        &fixture.run("bad", &["--resume"]),
        "--resume needs --checkpoint-dir",
    );
}

#[test]
fn selection_with_unrecorded_file_resumes() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang);
    let selection = ["--selection", "selection.json", "--jobs", "2"];
    succeeded(&fixture.run("whole", &selection));
    let mut args = selection.to_vec();
    args.extend(["--checkpoint-dir", "qo"]);
    succeeded(&fixture.run("first", &args));
    assert_eq!(checkpoint_paths(&fixture, "qo").len(), 3);
    args.push("--resume");
    let again = fixture.run("again", &args);
    succeeded(&again);
    assert_eq!(
        String::from_utf8_lossy(&again.stderr)
            .matches("reused (identity equal)")
            .count(),
        3
    );
    assert_eq!(fixture.outputs("again"), fixture.outputs("whole"));
    let selection_path = fixture.path("selection.json");
    let mut selection_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&selection_path).unwrap()).unwrap();
    selection_json["groups"][0]["files"]
        .as_array_mut()
        .unwrap()
        .reverse();
    fs::write(
        &selection_path,
        serde_json::to_vec(&selection_json).unwrap(),
    )
    .unwrap();
    let reordered = fixture.run("reordered", &args);
    succeeded(&reordered);
    assert_eq!(
        String::from_utf8_lossy(&reordered.stderr)
            .matches("reused (identity equal)")
            .count(),
        3
    );
    let reordered_whole = fixture.run("reordered-whole", &selection);
    succeeded(&reordered_whole);
    assert_eq!(
        fixture.outputs("reordered"),
        fixture.outputs("reordered-whole")
    );
    assert_eq!(console(&reordered), console(&reordered_whole));
}

#[test]
fn interrupted_run_preserves_completed_units_for_resume() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang);
    let mut child = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .current_dir(&fixture.0)
        .args([
            "current",
            "--checkout",
            "checkout",
            "--profile-directory",
            "profiles/sample",
            "--compile-database",
            "compile_commands.json",
            "--report",
            "interrupted/report.json",
            "--checkpoint-dir",
            "qo",
            "--jobs",
            "1",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let completed = loop {
        let count = fs::read_dir(fixture.path("qo"))
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "qo"))
                    .count()
            })
            .unwrap_or(0);
        if count > 0 {
            break count;
        }
        assert!(
            Instant::now() < deadline,
            "no unit checkpoint before timeout"
        );
        assert!(
            child.try_wait().unwrap().is_none(),
            "run exited before first checkpoint"
        );
        std::thread::sleep(Duration::from_millis(2));
    };
    assert!(completed < 6, "run finished before interruption point");
    child.kill().unwrap();
    let stopped = child.wait().unwrap();
    assert!(!stopped.success());
    let resumed = fixture.run(
        "resumed",
        &["--jobs", "2", "--checkpoint-dir", "qo", "--resume"],
    );
    succeeded(&resumed);
    let stderr = String::from_utf8_lossy(&resumed.stderr);
    assert!(stderr.contains("reused (identity equal)"), "{stderr}");
    assert!(stderr.contains("recomputed (no checkpoint)"), "{stderr}");
    assert_eq!(checkpoint_paths(&fixture, "qo").len(), 6);
    succeeded(&fixture.run("whole", &["--jobs", "2"]));
    assert_eq!(fixture.outputs("resumed"), fixture.outputs("whole"));
}

/// Card FL-02 (`CG16-BOUNDS-CONTRACT-TRANSPORT`, gateway rule 14j, schema 6):
/// a checkpointed `current` run with `QCORE_BOUNDS_PROPERTY` transports bounds
/// rows, body evidence and the bounds environment, producing outputs
/// byte-identical to the non-checkpointed run (and reusing checkpoints on
/// `--resume`, even when directed to a new bounds output path). Composing
/// checkpoints recorded without `QCORE_BOUNDS_PROPERTY` when
/// `QCORE_BOUNDS_PROPERTY` is set refuses fail-closed.
#[test]
fn a_checkpointed_run_transports_bounds_and_resumes_identically() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang);
    let qo_rows = fixture.path("qo-bounds/bounds.jsonl");
    let whole_rows = fixture.path("whole-bounds/bounds.jsonl");
    let resumed_rows = fixture.path("resumed-bounds/bounds.jsonl");

    let qo = fixture.run_with(
        "qo-bounds",
        &["--jobs", "2", "--checkpoint-dir", "qo"],
        Some(&qo_rows),
    );
    succeeded(&qo);
    let whole = fixture.run_with("whole-bounds", &["--jobs", "2"], Some(&whole_rows));
    succeeded(&whole);
    assert_eq!(
        fs::read(&qo_rows).unwrap(),
        fs::read(&whole_rows).unwrap(),
        "bounds.jsonl must match byte for byte"
    );
    assert_eq!(
        fs::read(qo_rows.with_extension("summary.json")).unwrap(),
        fs::read(whole_rows.with_extension("summary.json")).unwrap(),
        "bounds.summary.json must match byte for byte"
    );
    assert_eq!(
        fs::read(qo_rows.with_extension("contracts.json")).unwrap(),
        fs::read(whole_rows.with_extension("contracts.json")).unwrap(),
        "bounds.contracts.json must match byte for byte"
    );
    assert_eq!(
        fixture.outputs("qo-bounds"),
        fixture.outputs("whole-bounds")
    );

    // `--resume` reuses every checkpoint even when writing to a new bounds path.
    let resumed = fixture.run_with(
        "resumed-bounds",
        &["--jobs", "2", "--checkpoint-dir", "qo", "--resume"],
        Some(&resumed_rows),
    );
    succeeded(&resumed);
    let stderr = String::from_utf8_lossy(&resumed.stderr);
    assert!(stderr.contains("reused (identity equal)"), "{stderr}");
    assert!(!stderr.contains("recomputed"), "{stderr}");
    assert_eq!(
        fs::read(&resumed_rows).unwrap(),
        fs::read(&whole_rows).unwrap()
    );
    assert_eq!(
        fs::read(resumed_rows.with_extension("contracts.json")).unwrap(),
        fs::read(whole_rows.with_extension("contracts.json")).unwrap()
    );

    // Negative control: composing checkpoints recorded without bounds when
    // QCORE_BOUNDS_PROPERTY is set refuses fail-closed.
    let plain_qo = fixture.run("plain-qo", &["--jobs", "1", "--checkpoint-dir", "qo-plain"]);
    succeeded(&plain_qo);
    let plain_files = checkpoint_paths(&fixture, "qo-plain");
    let mut compose_cmd = Command::new(env!("CARGO_BIN_EXE_quirin-audit"));
    compose_cmd
        .current_dir(&fixture.0)
        .env("QCORE_BOUNDS_PROPERTY", fixture.path("bad-bounds.jsonl"))
        .args(["checkpoint", "compose", "--report", "bad/report.json"])
        .args(&plain_files);
    let bad = compose_cmd.output().unwrap();
    refused(&bad, "cannot compose the bounds selection");
    assert!(!fixture.path("bad-bounds.jsonl").exists());
}

/// Card FL-02 (`CG16-BOUNDS-CONTRACT-TRANSPORT`, gateway rule 14j, schema 6):
/// negative controls for stale bounds checkpoints:
///
/// 1. Changing the bounds environment (a contract clause) recomputes cached
///    checkpoints (`bounds environment differs`), and mixing old and new
///    checkpoints in `checkpoint compose` refuses (`bounds environment`).
/// 2. A unit body refuting its bounds declaration triggers phase two under a
///    non-empty bounds refutation table, recomputing cached checkpoints
///    (`bounds refutation table differs`) and withdrawing the declaration from
///    callers in other units (`Safe` → `Unknown`), byte-identical to a
///    non-checkpointed two-phase run.
#[test]
fn a_stale_bounds_checkpoint_recomputes_on_environment_or_refutation_change() {
    let Some(clang) = clang() else { return };
    let root = std::env::temp_dir().join(format!(
        "qcore-checkpoint-bounds-stale-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let checkout = root.join("checkout");
    fs::create_dir_all(checkout.join("alpha")).unwrap();
    let pick_keeps = "unsigned char pick(char *p) { return (unsigned char) p[1]; }\n";
    let pick_refutes = "unsigned char pick(char *p) { return (unsigned char) p[5]; }\n";
    let use_pick = "unsigned char pick(char *p);\n\
         unsigned char pick_caller(void) { char two[2]; two[0] = 1; two[1] = 2; return pick(two); }\n";
    fs::write(checkout.join("alpha/pick.c"), pick_keeps).unwrap();
    fs::write(checkout.join("alpha/use_pick.c"), use_pick).unwrap();
    git(&checkout, &["init", "--quiet"]);
    git(&checkout, &["add", "alpha"]);
    git(
        &checkout,
        &[
            "-c",
            "user.name=Checkpoint Bounds Fixture",
            "-c",
            "user.email=checkpoint@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "base",
        ],
    );
    let head = || {
        String::from_utf8(
            Command::new("git")
                .current_dir(&checkout)
                .args(["rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_owned()
    };

    let contracts_dir = root.join("providers/quirin-provider-alpha/contracts/alpha");
    fs::create_dir_all(&contracts_dir).unwrap();
    let bounds_v1 = "module contract;\n\
         extern fn pick(p: ptr<mut, u8>) -> u8\n\
         contract {\n\
             requires bounds_contract_v1;\n\
             quant checks p, Idx #i: 0 <= #i && #i < 2;\n\
             ensures normal bounds_frame_reads(p);\n\
         };\n";
    // The same admitted indices in other text: the pin no longer matches
    // (`contract-changed`), so the hold is the caller's only obstacle.
    let bounds_v2 = bounds_v1.replace("0 <= #i && #i < 2", "0 <= #i && #i <= 1");
    let resource = "module contract;\n\
         extern fn dispose(p: ptr<mut, u8>) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             requires resource_revision(flexible);\n\
             ensures normal resource_released(p, nonnull);\n\
             ensures normal resource_return_none();\n\
         };\n";
    fs::write(contracts_dir.join("meta.qv"), bounds_v1).unwrap();
    fs::write(contracts_dir.join("heap.qv"), resource).unwrap();
    fs::write(
        root.join("providers/contract-load-path.json"),
        serde_json::to_string_pretty(&json!({
            "schema_version": 1,
            "crates": [{
                "name": "quirin-provider-alpha",
                "namespace": "alpha",
                "version": "0.1.0",
                "contracts": "quirin-provider-alpha/contracts",
                "dependencies": [],
                "modules": ["alpha/heap.qv", "alpha/meta.qv"],
                "published": {},
                "resource_view": ["alpha/heap.qv"],
                "bounds_view": ["alpha/meta.qv"],
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("contracts.json"),
        json!({
            "schema_version": 2,
            "load_path": "providers/contract-load-path.json",
            "modules": ["quirin-provider-alpha:alpha/heap.qv"],
        })
        .to_string(),
    )
    .unwrap();

    let write_profile = |commit: &str, pick_src: &str| {
        let profile = root.join("profiles/sample");
        fs::create_dir_all(&profile).unwrap();
        fs::write(
            profile.join("profile.json"),
            json!({
                "schema_version": 1,
                "source_set": "sample",
                "pins": {"sample": {"git_commit": commit, "clean_paths": [], "description": "bounds checkpoint fixture"}},
                "libraries": {"alpha": {
                    "pin": "sample",
                    "source_roots": [{"root": "alpha", "selection": "top_level"}],
                    "audited_files": [
                        {"path": "alpha/pick.c", "sha256": sha256_hex(pick_src.as_bytes())},
                        {"path": "alpha/use_pick.c", "sha256": sha256_hex(use_pick.as_bytes())},
                    ],
                    "source_witnesses": [], "permitted_mechanisms": [], "operation_summaries": {},
                    "api_dispositions": {}, "accepted_builds": [], "required_evidence": [], "typed_import": null,
                    "callback_summaries": {}, "boolean_field_models": [], "provider": null,
                }},
                "resource_contract_manifest": "../../contracts.json",
                "provider_manifests": [],
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            profile.join("audit.json"),
            json!({"schema_version": 1, "libraries": [{"library": "alpha", "label": null}]})
                .to_string(),
        )
        .unwrap();
    };
    write_profile(&head(), pick_keeps);
    fs::write(
        root.join("compile_commands.json"),
        json!([
            {
                "directory": checkout,
                "file": "alpha/pick.c",
                "arguments": [&clang, "-std=c11", "-c", "alpha/pick.c", "-o", "alpha/pick.o"],
            },
            {
                "directory": checkout,
                "file": "alpha/use_pick.c",
                "arguments": [&clang, "-std=c11", "-c", "alpha/use_pick.c", "-o", "alpha/use_pick.o"],
            },
        ])
        .to_string(),
    )
    .unwrap();

    let pin_bounds = || {
        let out = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&root)
            .args([
                "pin",
                "--bounds",
                "--source-root",
                "checkout",
                "--load-path",
                "providers/contract-load-path.json",
            ])
            .output()
            .unwrap();
        succeeded(&out);
    };
    let run_current = |out_dir: &str, extra: &[&str], bounds_file: &str| {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&root)
            .env("QCORE_BOUNDS_PROPERTY", root.join(bounds_file))
            .args([
                "current",
                "--checkout",
                "checkout",
                "--profile-directory",
                "profiles/sample",
                "--compile-database",
                "compile_commands.json",
                "--report",
                &format!("{out_dir}/report.json"),
                "--monkey-source-report",
                &format!("{out_dir}/monkey-source.json"),
            ])
            .args(extra)
            .output()
            .unwrap()
    };
    let verdict_of = |bounds_file: &str, func: &str| -> String {
        fs::read_to_string(root.join(bounds_file))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .find(|row| row["function"] == func)
            .unwrap()["bounds"]["verdict"]
            .as_str()
            .unwrap()
            .to_owned()
    };

    // 1. Clean pinned run: `pick_caller` is Safe, byte-identical to whole run.
    pin_bounds();
    succeeded(&run_current(
        "clean-qo",
        &["--jobs", "1", "--checkpoint-dir", "qo"],
        "clean-qo/bounds.jsonl",
    ));
    succeeded(&run_current(
        "clean-whole",
        &["--jobs", "1"],
        "clean-whole/bounds.jsonl",
    ));
    assert_eq!(verdict_of("clean-qo/bounds.jsonl", "pick_caller"), "Safe");
    assert_eq!(
        fs::read(root.join("clean-qo/bounds.jsonl")).unwrap(),
        fs::read(root.join("clean-whole/bounds.jsonl")).unwrap()
    );

    // Save one v1 checkpoint to test cross-environment compose refusal.
    // The files the run record names, never a directory walk.
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("qo/checkpoint-run.json")).unwrap()).unwrap();
    let v1_files: Vec<PathBuf> = record["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| root.join(format!("qo/{}.qo", group["group"].as_str().unwrap())))
        .collect();
    assert_eq!(v1_files.len(), 2);
    let saved_v1 = root.join("saved-v1.qo");
    fs::copy(&v1_files[0], &saved_v1).unwrap();

    // 2. Changed bounds environment (contract clause edited without re-pin):
    //    `--resume` recomputes (`bounds environment differs`) and `pick_caller`
    //    drops from Safe to Pending; composing a v1 checkpoint with a v2 one
    //    refuses (`bounds environment`).
    fs::write(contracts_dir.join("meta.qv"), &bounds_v2).unwrap();
    let changed = run_current(
        "changed-qo",
        &["--jobs", "1", "--checkpoint-dir", "qo", "--resume"],
        "changed-qo/bounds.jsonl",
    );
    succeeded(&changed);
    let stderr = String::from_utf8_lossy(&changed.stderr);
    assert!(
        stderr.contains("recomputed (bounds environment differs)"),
        "{stderr}"
    );
    assert_eq!(
        verdict_of("changed-qo/bounds.jsonl", "pick_caller"),
        "Pending"
    );

    let mut mix_cmd = Command::new(env!("CARGO_BIN_EXE_quirin-audit"));
    mix_cmd
        .current_dir(&root)
        .env("QCORE_BOUNDS_PROPERTY", root.join("mixed/bounds.jsonl"))
        .args(["checkpoint", "compose", "--report", "mixed/report.json"])
        .arg(&saved_v1)
        .arg(&v1_files[1]);
    let mixed = mix_cmd.output().unwrap();
    refused(&mixed, "bounds environment");

    // 3. Cross-unit bounds refutation under checkpoints: restore bounds_v1,
    //    make `pick.c` refute its declaration, commit and re-pin. Phase one
    //    finds the refutation; phase two recomputes cached checkpoints under
    //    the non-empty bounds refutation table (`bounds refutation table
    //    differs`), withdrawing `pick` from `pick_caller` (`Safe` -> `Unknown`),
    //    byte-identical to the non-checkpointed two-phase run.
    fs::write(contracts_dir.join("meta.qv"), bounds_v1).unwrap();
    fs::write(checkout.join("alpha/pick.c"), pick_refutes).unwrap();
    git(&checkout, &["add", "alpha/pick.c"]);
    git(
        &checkout,
        &[
            "-c",
            "user.name=Checkpoint Bounds Fixture",
            "-c",
            "user.email=checkpoint@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "refute",
        ],
    );
    write_profile(&head(), pick_refutes);
    pin_bounds();
    let refuted_qo = run_current(
        "refute-qo",
        &["--jobs", "1", "--checkpoint-dir", "qo-refute", "--resume"],
        "refute-qo/bounds.jsonl",
    );
    succeeded(&refuted_qo);
    let stderr = String::from_utf8_lossy(&refuted_qo.stderr);
    assert!(
        stderr.contains("recomputed (bounds refutation table differs)"),
        "{stderr}"
    );
    succeeded(&run_current(
        "refute-whole",
        &["--jobs", "1"],
        "refute-whole/bounds.jsonl",
    ));
    assert_eq!(
        verdict_of("refute-qo/bounds.jsonl", "pick_caller"),
        "Unknown"
    );
    assert_eq!(
        fs::read(root.join("refute-qo/bounds.jsonl")).unwrap(),
        fs::read(root.join("refute-whole/bounds.jsonl")).unwrap()
    );
    assert_eq!(
        fs::read(root.join("refute-qo/bounds.contracts.json")).unwrap(),
        fs::read(root.join("refute-whole/bounds.contracts.json")).unwrap()
    );
}

/// Card CHECKPOINT-COMPOSITION-OMITS-PRODUCTS: a fresh run, a `--checkpoint-dir`
/// fill run, its `--resume` run, and a standalone `checkpoint compose` run
/// produce byte-identical artifacts for EVERY report file, including
/// `<report>.components.json` and `callback_members.lifetime_protocols` in
/// `<report>.contracts.json`.
#[test]
fn checkpointed_runs_compose_components_and_lifetime_protocols_byte_identically() {
    let Some(driver) = clang() else { return };
    let fixture = Fixture::new(&driver);
    let lifetime_contract = format!(
        "{HEAP}\n\
extern fn register_collector(ins: ptr<mut, u8>, cb_collect: fnptr, config: ptr<mut, u8>) -> i32\n\
contract {{\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_borrowed(ins);\n\
    ensures normal resource_borrowed(cb_collect);\n\
    ensures normal resource_borrowed(config);\n\
    quant registered #coll: sample_collector.event |-> sample_collector.evl;\n\
    ensures normal resource_return_none();\n\
}};\n"
    );
    fs::write(fixture.path("contracts/heap.qcore"), lifetime_contract).unwrap();

    let fresh = fixture.run("fresh", &["--jobs", "1"]);
    succeeded(&fresh);
    let fill = fixture.run("fill", &["--jobs", "2", "--checkpoint-dir", "qo"]);
    succeeded(&fill);
    let resume = fixture.run(
        "resume",
        &["--jobs", "2", "--checkpoint-dir", "qo", "--resume"],
    );
    succeeded(&resume);
    assert_eq!(
        String::from_utf8_lossy(&resume.stderr)
            .matches("reused (identity equal)")
            .count(),
        6
    );

    let paths = checkpoint_paths(&fixture, "qo");
    let mut compose_args = vec!["compose"];
    let path_strings = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>();
    compose_args.extend(path_strings.iter().map(String::as_str));
    compose_args.extend([
        "--report",
        "composed/report.json",
        "--monkey-source-report",
        "composed/monkey-source.json",
    ]);
    let composed = fixture.checkpoint(&compose_args);
    succeeded(&composed);

    let list_files = |dir: &str| -> Vec<String> {
        let mut names = fs::read_dir(fixture.path(dir))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| !name.ends_with(".invocation.json"))
            .collect::<Vec<_>>();
        names.sort();
        names
    };
    let expected_files = list_files("fresh");
    assert!(
        expected_files.contains(&"report.components.json".to_owned()),
        "fresh run must write report.components.json: {expected_files:?}"
    );
    for dir in ["fill", "resume", "composed"] {
        assert_eq!(
            list_files(dir),
            expected_files,
            "file set differs for {dir}"
        );
        for name in &expected_files {
            assert_eq!(
                fs::read(fixture.path(&format!("{dir}/{name}"))).unwrap(),
                fs::read(fixture.path(&format!("fresh/{name}"))).unwrap(),
                "{dir}/{name} differs from fresh/{name}"
            );
        }
    }
    assert_eq!(console(&fill), console(&fresh));
    assert_eq!(console(&resume), console(&fresh));
    assert_eq!(console(&composed), console(&fresh));

    // Verify `.components.json` re-derives the report.
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.path("fill/report.json")).unwrap()).unwrap();
    let sidecar: qcore_schemas::composition::ComponentSidecar =
        serde_json::from_slice(&fs::read(fixture.path("fill/report.components.json")).unwrap())
            .unwrap();
    let summary = qcore_audit::report_components::check(&report, &sidecar).unwrap();
    assert_eq!(summary.rows, 6);
    assert_eq!(summary.conflicts, 0);

    // Verify `.contracts.json` carries `callback_members.lifetime_protocols`.
    let contracts: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.path("fill/report.contracts.json")).unwrap())
            .unwrap();
    let protocols = &contracts["callback_members"]["lifetime_protocols"];
    assert_eq!(protocols["demoted"], json!([]));
    let entries = protocols["evidence"]["protocols"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["host"], "register_collector");
}

#[test]
fn prepass_checkpoint_reuses_on_resume_and_fails_closed_on_changes_or_corruption() {
    let Some(clang) = clang() else { return };
    let root = std::env::temp_dir().join(format!(
        "qcore-checkpoint-prepass-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&root);
    let checkout = root.join("checkout");
    let records = "\
typedef void log_fn(void *);
struct conf_s { log_fn *err_cb; };
struct handle_s { int kind; struct conf_s conf; };
void serve_err(struct handle_s *rk);
void pause_loop(int id, unsigned char *ins);
";
    let use_c = format!(
        "{records}\
void use_err(struct handle_s *h) {{ serve_err(h); }}\n\
void use_pause(unsigned char *ins) {{ pause_loop(1, ins); }}\n"
    );
    let aside_clean = format!("{records}int aside_marker(void) {{ return 0; }}\n");
    let aside_stores = format!(
        "{records}\
unsigned char *alloc_leak(void);\n\
static void leaky_cb(void *p) {{ (void)p; (void)alloc_leak(); }}\n\
void wire_cb(struct handle_s *h) {{ h->conf.err_cb = leaky_cb; }}\n"
    );
    let files = [
        ("alpha/use.c", use_c.as_str()),
        ("extra/aside.c", aside_clean.as_str()),
    ];
    for (rel, text) in files {
        let path = checkout.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    git(&checkout, &["init", "--quiet"]);
    git(&checkout, &["add", "alpha", "extra"]);
    git(
        &checkout,
        &[
            "-c",
            "user.name=Prepass Checkpoint Fixture",
            "-c",
            "user.email=prepass-checkpoint@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "Prepass checkpoint fixture",
        ],
    );
    let commit = String::from_utf8(
        Command::new("git")
            .current_dir(&checkout)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_owned();

    let contracts_v1 = "module contract;\n\
extern fn serve_err(rk: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_borrowed(rk);\n\
    ensures normal resource_callback_member_invoked(rk, handle_s.conf.err_cb, rk);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn pause_loop(id: i32, ins: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_loop_owner(ins, mutate);\n\
    ensures normal resource_borrowed(id);\n\
    ensures normal resource_borrowed(ins);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn alloc_leak() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n";
    let contracts_v2 = format!(
        "{contracts_v1}\
extern fn extra_unused() -> unit\n\
contract {{\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_none();\n\
}};\n"
    );

    fs::create_dir_all(root.join("contracts")).unwrap();
    fs::write(root.join("contracts/prepass.qcore"), contracts_v1).unwrap();
    fs::write(
        root.join("contracts.json"),
        json!({"schema_version": 1, "modules": ["contracts/prepass.qcore"]}).to_string(),
    )
    .unwrap();
    let profile = root.join("profiles/sample");
    fs::create_dir_all(&profile).unwrap();
    fs::write(
        profile.join("profile.json"),
        json!({
            "schema_version": 1,
            "source_set": "sample",
            "pins": {"sample": {"git_commit": commit, "clean_paths": [], "description": "prepass checkpoint fixture"}},
            "libraries": {
                "alpha": {
                    "pin": "sample",
                    "source_roots": [{"root": "alpha", "selection": "top_level"}],
                    "audited_files": [{"path": "alpha/use.c", "sha256": sha256_hex(use_c.as_bytes())}],
                    "source_witnesses": [],
                    "permitted_mechanisms": [],
                    "operation_summaries": {},
                    "api_dispositions": {},
                    "accepted_builds": [],
                    "required_evidence": [],
                    "typed_import": null,
                    "callback_summaries": {},
                    "boolean_field_models": [],
                    "provider": null
                }
            },
            "resource_contract_manifest": "../../contracts.json",
            "provider_manifests": []
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        profile.join("audit.json"),
        json!({"schema_version": 1, "libraries": [{"library": "alpha", "label": null}]})
            .to_string(),
    )
    .unwrap();

    let write_db = |extra_flag: Option<&str>| {
        let mut entries = Vec::new();
        for (rel, _) in files {
            let mut args = vec![clang.to_string_lossy().into_owned(), "-std=c11".to_owned()];
            if let Some(flag) = extra_flag {
                args.push(flag.to_owned());
            }
            args.extend([
                "-c".to_owned(),
                rel.to_owned(),
                "-o".to_owned(),
                rel.replace(".c", ".o"),
            ]);
            entries.push(json!({
                "directory": checkout,
                "file": rel,
                "arguments": args,
            }));
        }
        fs::write(
            root.join("compile_commands.json"),
            serde_json::to_string(&entries).unwrap(),
        )
        .unwrap();
    };
    write_db(None);

    let run_current = |out: &str, extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&root)
            .env_remove("QCORE_BOUNDS_PROPERTY")
            .args([
                "current",
                "--checkout",
                "checkout",
                "--profile-directory",
                "profiles/sample",
                "--compile-database",
                "compile_commands.json",
                "--report",
                &format!("{out}/report.json"),
                "--monkey-source-report",
                &format!("{out}/monkey-source.json"),
            ])
            .args(extra)
            .output()
            .unwrap()
    };
    let outputs = |out: &str| -> Vec<Vec<u8>> {
        [
            "report.json",
            "report.contracts.json",
            "report.chunk-contracts.json",
            "report.source-effects.json",
            "monkey-source.json",
        ]
        .iter()
        .map(|name| fs::read(root.join(out).join(name)).unwrap())
        .collect()
    };
    let run_record = |dir: &str| -> serde_json::Value {
        serde_json::from_slice(&fs::read(root.join(dir).join("checkpoint-run.json")).unwrap())
            .unwrap()
    };

    // 1. Whole run vs fill run: byte-identical outputs and sealed prepass.qop.
    let whole = run_current("whole", &["--jobs", "1"]);
    succeeded(&whole);
    let fill = run_current("fill", &["--jobs", "1", "--checkpoint-dir", "qo"]);
    succeeded(&fill);
    assert_eq!(outputs("fill"), outputs("whole"));
    assert_eq!(console(&fill), console(&whole));
    let prepass_path = root.join("qo/prepass.qop");
    assert!(prepass_path.is_file(), "prepass.qop must be written");
    let (sealed, _) = PrepassCheckpoint::open_and_verify(&prepass_path).unwrap();
    assert!(
        sealed.member_prepass.prepass.is_some(),
        "member pre-pass product must be checkpointed"
    );
    assert!(
        sealed.sync_prepass.prepass.is_some(),
        "sync pre-pass product must be checkpointed"
    );
    let fill_record = run_record("qo");
    assert_eq!(fill_record["prepass"]["decision"], "computed");
    assert_eq!(fill_record["prepass"]["reason"], "resume not requested");
    let saved_prepass_bytes = fs::read(&prepass_path).unwrap();

    // 2. `--resume --verbose` on unchanged inputs reuses prepass.qop without
    //    re-running either pre-pass and produces byte-identical outputs.
    let resumed = run_current(
        "resumed",
        &[
            "--jobs",
            "2",
            "--checkpoint-dir",
            "qo",
            "--resume",
            "--verbose",
        ],
    );
    succeeded(&resumed);
    assert_eq!(outputs("resumed"), outputs("whole"));
    assert_eq!(console(&resumed), console(&whole));
    assert_eq!(fs::read(&prepass_path).unwrap(), saved_prepass_bytes);
    let resumed_stderr = String::from_utf8_lossy(&resumed.stderr);
    assert!(
        resumed_stderr.contains("prepass checkpoint: reused (prepass identity equal)"),
        "{resumed_stderr}"
    );
    assert!(
        !resumed_stderr.contains("[current-audit] member facts pre-pass:"),
        "member pre-pass must not rerun on resume:\n{resumed_stderr}"
    );
    assert!(
        !resumed_stderr.contains("[current-audit] sync pre-pass:"),
        "sync pre-pass must not rerun on resume:\n{resumed_stderr}"
    );
    let resumed_record = run_record("qo");
    assert_eq!(resumed_record["prepass"]["decision"], "reused");
    assert_eq!(
        resumed_record["prepass"]["reason"],
        "prepass identity equal"
    );

    // 3. Corrupt prepass.qop fails closed (refuses, recomputes, matches fresh).
    let mut tampered = saved_prepass_bytes.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0x01;
    fs::write(&prepass_path, &tampered).unwrap();
    let corrupt = run_current(
        "corrupt",
        &["--jobs", "1", "--checkpoint-dir", "qo", "--resume"],
    );
    succeeded(&corrupt);
    let corrupt_stderr = String::from_utf8_lossy(&corrupt.stderr);
    assert!(
        corrupt_stderr.contains("prepass checkpoint: computed (prepass checkpoint refused:"),
        "{corrupt_stderr}"
    );
    assert_eq!(outputs("corrupt"), outputs("whole"));
    assert_eq!(run_record("qo")["prepass"]["decision"], "computed");

    // 4. Editing an unselected source in the compile database invalidates
    //    prepass.qop (fail-closed) and recomputes member facts accurately.
    fs::write(checkout.join("extra/aside.c"), &aside_stores).unwrap();
    let dirty = run_current(
        "dirty",
        &["--jobs", "1", "--checkpoint-dir", "qo", "--resume"],
    );
    succeeded(&dirty);
    let dirty_stderr = String::from_utf8_lossy(&dirty.stderr);
    assert!(
        dirty_stderr.contains("prepass checkpoint: computed (worktree state differs)"),
        "{dirty_stderr}"
    );
    let dirty_whole = run_current("dirty-whole", &["--jobs", "1"]);
    succeeded(&dirty_whole);
    assert_eq!(outputs("dirty"), outputs("dirty-whole"));
    assert_ne!(outputs("dirty"), outputs("whole"));

    // Restore aside.c so subsequent checks isolate DB and contract changes.
    fs::write(checkout.join("extra/aside.c"), &aside_clean).unwrap();
    succeeded(&run_current(
        "restored",
        &["--jobs", "1", "--checkpoint-dir", "qo", "--resume"],
    ));

    // 5. Changing compile_commands.json invalidates prepass.qop.
    write_db(Some("-DEXTRA_PREPASS_FLAG=1"));
    let db_changed = run_current(
        "db-changed",
        &["--jobs", "1", "--checkpoint-dir", "qo", "--resume"],
    );
    succeeded(&db_changed);
    let db_stderr = String::from_utf8_lossy(&db_changed.stderr);
    assert!(
        db_stderr.contains("prepass checkpoint: computed (compile database differs)"),
        "{db_stderr}"
    );
    let db_whole = run_current("db-whole", &["--jobs", "1"]);
    succeeded(&db_whole);
    assert_eq!(outputs("db-changed"), outputs("db-whole"));

    // 6. Changing contracts invalidates prepass.qop.
    fs::write(root.join("contracts/prepass.qcore"), &contracts_v2).unwrap();
    let contracts_changed = run_current(
        "contracts-changed",
        &["--jobs", "1", "--checkpoint-dir", "qo", "--resume"],
    );
    succeeded(&contracts_changed);
    let contracts_stderr = String::from_utf8_lossy(&contracts_changed.stderr);
    assert!(
        contracts_stderr.contains("prepass checkpoint: computed (contract set differs)"),
        "{contracts_stderr}"
    );
    let contracts_whole = run_current("contracts-whole", &["--jobs", "1"]);
    succeeded(&contracts_whole);
    assert_eq!(outputs("contracts-changed"), outputs("contracts-whole"));

    let _ = fs::remove_dir_all(&root);
}
