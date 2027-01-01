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

//! Card **W45-CHECKPOINT-CONTRACTS-AND-CONFIGURED-ROUTES**: per-unit `.qo`
//! checkpoint sealing, resume, composition and fail-closed identity
//! verification for `quirin-audit contracts` and `quirin-audit CONFIG.json`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_contract::profile_loader::sha256_hex;
use serde_json::{Value, json};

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

const HEAP_ALT: &str = "module contract;\n\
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
};\n\
extern fn unused_extra() -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_none();\n\
};\n";

fn temp_root(prefix: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "{prefix}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn run_audit(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .args(args)
        .env_remove("QCORE_AUDIT_JOBS")
        .env_remove("QCORE_BOUNDS_PROPERTY")
        .env_remove("QCORE_NULL_PROPERTY")
        .env_remove("QCORE_OUTER_PROJECTION")
        .env_remove("QCORE_LOOP_MEASURE_PROPERTY")
        .output()
        .unwrap()
}

fn succeeded(output: &Output) {
    assert!(
        output.status.success(),
        "expected success, got {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn refused(output: &Output, expected: &str) {
    assert!(
        !output.status.success(),
        "expected refusal containing `{expected}`, but succeeded\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(expected),
        "expected stderr containing `{expected}`, got:\n{stderr}"
    );
}

fn qo_files(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "qo"))
        .collect();
    paths.sort();
    paths
}

fn read_run_record(dir: &Path) -> Value {
    let bytes = fs::read(dir.join("checkpoint-run.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn contracts_outputs(report: &Path) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    (
        fs::read(report).unwrap(),
        fs::read(report.with_extension("components.json")).unwrap(),
        fs::read(report.with_extension("contracts.json")).unwrap(),
    )
}

fn configured_outputs(report: &Path) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    (
        fs::read(report).unwrap(),
        fs::read(report.with_extension("components.json")).unwrap(),
        fs::read(report.with_extension("assumptions.json")).unwrap(),
    )
}

struct ContractsFixture {
    root: PathBuf,
}

impl ContractsFixture {
    fn new() -> Self {
        let root = temp_root("qcore-ckpt-contracts");
        let src = root.join("src");
        let inc = root.join("inc");
        fs::create_dir_all(src.join("alpha")).unwrap();
        fs::create_dir_all(src.join("beta")).unwrap();
        fs::create_dir_all(&inc).unwrap();
        fs::write(inc.join("defs.h"), "#define THRESHOLD 1\n").unwrap();
        fs::write(
            src.join("alpha/a0.c"),
            "#include \"defs.h\"\n\
             unsigned char *alloc(void);\nvoid dispose(unsigned char *p);\n\
             void a0(int c) { unsigned char *p = alloc(); if (c > THRESHOLD) dispose(p); }\n\
             void a0_ok(void) { unsigned char *p = alloc(); dispose(p); }\n",
        )
        .unwrap();
        fs::write(
            src.join("alpha/a1.c"),
            "unsigned char *alloc(void);\nvoid dispose(unsigned char *p);\n\
             void a1_ok(void) { unsigned char *p = alloc(); dispose(p); }\n",
        )
        .unwrap();
        fs::write(src.join("beta/data.c"), "int beta_table[4];\n").unwrap();
        fs::write(
            src.join("beta/missing.c"),
            "#include \"does_not_exist.h\"\nint x;\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("contracts")).unwrap();
        fs::write(root.join("contracts/heap.qv"), HEAP).unwrap();
        fs::write(
            root.join("contracts.json"),
            json!({"schema_version": 1, "modules": ["contracts/heap.qv"]}).to_string(),
        )
        .unwrap();
        Self { root }
    }

    fn run(&self, report: &Path, extra: &[&str]) -> Output {
        let src = self.root.join("src");
        let inc = self.root.join("inc");
        let manifest = self.root.join("contracts.json");
        let mut args: Vec<String> = vec![
            "contracts".into(),
            "--source-root".into(),
            src.display().to_string(),
            "-I".into(),
            inc.display().to_string(),
            "--contract-manifest".into(),
            manifest.display().to_string(),
            "--report".into(),
            report.display().to_string(),
            "alpha".into(),
            "beta".into(),
        ];
        args.extend(extra.iter().map(|arg| (*arg).to_owned()));
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        run_audit(&refs)
    }
}

impl Drop for ContractsFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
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

struct ConfiguredFixture {
    root: PathBuf,
    driver: PathBuf,
}

impl ConfiguredFixture {
    fn new(driver: &Path) -> Self {
        let root = temp_root("qcore-ckpt-configured");
        let checkout = root.join("checkout");
        let unit_defs = [
            (
                "alpha/a0.c",
                "unsigned char *alloc(void);\nvoid dispose(unsigned char *p);\n\
                 void a0(int c) { unsigned char *p = alloc(); if (c > 0) dispose(p); }\n\
                 void a0_ok(void) { unsigned char *p = alloc(); dispose(p); }\n",
            ),
            (
                "alpha/a1.c",
                "unsigned char *alloc(void);\nvoid dispose(unsigned char *p);\n\
                 void a1_ok(void) { unsigned char *p = alloc(); dispose(p); }\n",
            ),
            (
                "beta/b0.c",
                "unsigned char *alloc(void);\nvoid dispose(unsigned char *p);\n\
                 void b0(int c) { unsigned char *p = alloc(); if (c > 1) dispose(p); }\n",
            ),
            ("beta/data.c", "int beta_table[4];\n"),
        ];
        for (rel, text) in &unit_defs {
            let path = checkout.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
        }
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
                "Configured checkpoint fixture",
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
        fs::write(root.join("contracts/heap.qv"), HEAP).unwrap();
        fs::write(
            root.join("contracts.json"),
            json!({"schema_version": 1, "modules": ["contracts/heap.qv"]}).to_string(),
        )
        .unwrap();
        let make_library = |name: &str| {
            let files: Vec<Value> = unit_defs
                .iter()
                .filter(|(rel, _)| rel.starts_with(name))
                .map(|(rel, text)| json!({"path": rel, "sha256": sha256_hex(text.as_bytes())}))
                .collect();
            json!({
                "pin": "sample",
                "source_roots": [{"root": name, "selection": "top_level"}],
                "audited_files": files,
                "source_witnesses": [],
                "permitted_mechanisms": [],
                "operation_summaries": {},
                "api_dispositions": {},
                "accepted_builds": [],
                "required_evidence": [],
                "typed_import": null,
                "callback_summaries": {},
                "boolean_field_models": [],
                "provider": null,
            })
        };
        let profile = root.join("profiles/sample");
        fs::create_dir_all(&profile).unwrap();
        fs::write(
            profile.join("profile.json"),
            json!({
                "schema_version": 1,
                "source_set": "sample",
                "pins": {
                    "sample": {
                        "git_commit": commit,
                        "clean_paths": [],
                        "description": "configured checkpoint fixture"
                    }
                },
                "resource_contract_manifest": "../../contracts.json",
                "provider_manifests": [],
                "libraries": {
                    "alpha": make_library("alpha"),
                    "beta": make_library("beta"),
                }
            })
            .to_string(),
        )
        .unwrap();
        let compile_db: Vec<Value> = unit_defs
            .iter()
            .map(|(rel, _)| {
                let file = checkout.join(rel);
                // Quoted: a Windows path has backslashes and may have spaces.
                json!({
                    "directory": checkout,
                    "command": format!("'{}' -std=gnu17 -c '{}'", driver.display(), file.display()),
                    "file": file,
                })
            })
            .collect();
        fs::write(
            root.join("compile_commands.json"),
            serde_json::to_vec_pretty(&compile_db).unwrap(),
        )
        .unwrap();
        Self {
            root,
            driver: driver.to_path_buf(),
        }
    }

    fn write_config(&self, name: &str, report_rel: &str, extra: Value) -> PathBuf {
        let mut config = json!({
            "schema_version": 1,
            "profile_directory": "profiles/sample",
            "checkout": "checkout",
            "compile_database": "compile_commands.json",
            "libraries": ["alpha", "beta"],
            "report": report_rel,
        });
        if let Some(obj) = extra.as_object() {
            for (key, value) in obj {
                config[key] = value.clone();
            }
        }
        let path = self.root.join(name);
        fs::write(&path, serde_json::to_vec_pretty(&config).unwrap()).unwrap();
        path
    }
}

impl Drop for ConfiguredFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn contracts_route_checkpointed_and_resumed_are_byte_identical_to_whole_run() {
    if clang().is_none() {
        return;
    }
    let fixture = ContractsFixture::new();
    let whole_report = fixture.root.join("out-whole/report.json");
    let ckpt_dir = fixture.root.join("checkpoints");
    let ckpt_report = fixture.root.join("out-ckpt/report.json");
    let resumed_report = fixture.root.join("out-resumed/report.json");

    succeeded(&fixture.run(&whole_report, &["--jobs", "1"]));
    let whole = contracts_outputs(&whole_report);

    // Fresh checkpointed run at 2 jobs.
    let ckpt_arg = ckpt_dir.display().to_string();
    let first = fixture.run(
        &ckpt_report,
        &["--jobs", "2", "--checkpoint-dir", &ckpt_arg],
    );
    succeeded(&first);
    assert_eq!(qo_files(&ckpt_dir).len(), 4);
    assert_eq!(
        contracts_outputs(&ckpt_report),
        whole,
        "checkpointed contracts run must be byte-identical to whole run"
    );
    let first_record = read_run_record(&ckpt_dir);
    assert_eq!(first_record["route"], "contracts");
    assert_eq!(first_record["groups"].as_array().unwrap().len(), 4);

    // Resumed run: all 4 units reused and outputs byte-identical to whole run.
    let resumed = fixture.run(
        &resumed_report,
        &["--jobs", "2", "--checkpoint-dir", &ckpt_arg, "--resume"],
    );
    succeeded(&resumed);
    let resumed_stderr = String::from_utf8_lossy(&resumed.stderr);
    assert_eq!(
        resumed_stderr.matches("reused (identity equal)").count(),
        4,
        "expected all 4 units reused:\n{resumed_stderr}"
    );
    assert_eq!(
        contracts_outputs(&resumed_report),
        whole,
        "resumed contracts run must be byte-identical to whole run"
    );

    // Edit included header `defs.h` (only `alpha/a0.c` includes it): only 1 unit recomputes.
    fs::write(fixture.root.join("inc/defs.h"), "#define THRESHOLD 2\n").unwrap();
    let after_hdr_whole = fixture.root.join("out-hdr-whole/report.json");
    let after_hdr_resumed = fixture.root.join("out-hdr-resumed/report.json");
    succeeded(&fixture.run(&after_hdr_whole, &["--jobs", "1"]));
    let hdr_resumed = fixture.run(
        &after_hdr_resumed,
        &["--jobs", "2", "--checkpoint-dir", &ckpt_arg, "--resume"],
    );
    succeeded(&hdr_resumed);
    let hdr_stderr = String::from_utf8_lossy(&hdr_resumed.stderr);
    assert_eq!(
        hdr_stderr.matches("reused (identity equal)").count(),
        3,
        "expected 3 unaffected units reused:\n{hdr_stderr}"
    );
    assert_eq!(
        hdr_stderr
            .matches("recomputed (unit inputs differ)")
            .count(),
        1,
        "expected 1 unit including defs.h recomputed:\n{hdr_stderr}"
    );
    assert_eq!(
        contracts_outputs(&after_hdr_resumed),
        contracts_outputs(&after_hdr_whole),
        "partial resume after header edit must be byte-identical to whole run"
    );
}

#[test]
fn configured_route_checkpointed_and_resumed_are_byte_identical_to_whole_run() {
    let Some(driver) = clang() else {
        return;
    };
    let fixture = ConfiguredFixture::new(&driver);
    let _ = &fixture.driver;
    let whole_cfg = fixture.write_config("whole.json", "out-whole/report.json", json!({}));
    let ckpt_cfg = fixture.write_config("ckpt.json", "out-ckpt/report.json", json!({}));
    let resumed_cfg = fixture.write_config("resumed.json", "out-resumed/report.json", json!({}));
    let ckpt_dir = fixture.root.join("checkpoints");

    succeeded(&run_audit(&[
        "--jobs",
        "1",
        &whole_cfg.display().to_string(),
    ]));
    let whole = configured_outputs(&fixture.root.join("out-whole/report.json"));

    // Fresh checkpointed run at 2 jobs via CLI flags.
    let ckpt_arg = ckpt_dir.display().to_string();
    let first = run_audit(&[
        &ckpt_cfg.display().to_string(),
        "--jobs",
        "2",
        "--checkpoint-dir",
        &ckpt_arg,
    ]);
    succeeded(&first);
    assert_eq!(qo_files(&ckpt_dir).len(), 4);
    assert_eq!(
        configured_outputs(&fixture.root.join("out-ckpt/report.json")),
        whole,
        "checkpointed configured run must be byte-identical to whole run"
    );
    let first_record = read_run_record(&ckpt_dir);
    assert_eq!(first_record["route"], "configured");
    assert_eq!(first_record["groups"].as_array().unwrap().len(), 4);

    // Resumed run via CLI flags: all 4 units reused and byte-identical.
    let resumed = run_audit(&[
        "--checkpoint-dir",
        &ckpt_arg,
        "--resume",
        "--jobs",
        "2",
        &resumed_cfg.display().to_string(),
    ]);
    succeeded(&resumed);
    let resumed_stderr = String::from_utf8_lossy(&resumed.stderr);
    assert_eq!(
        resumed_stderr.matches("reused (identity equal)").count(),
        4,
        "expected all 4 units reused:\n{resumed_stderr}"
    );
    assert_eq!(
        configured_outputs(&fixture.root.join("out-resumed/report.json")),
        whole,
        "resumed configured run must be byte-identical to whole run"
    );

    // Resumed run via config fields `checkpoint_dir` + `resume`.
    let cfg_resumed = fixture.write_config(
        "cfg_resumed.json",
        "out-cfg-resumed/report.json",
        json!({"checkpoint_dir": "checkpoints", "resume": true}),
    );
    let from_cfg = run_audit(&[&cfg_resumed.display().to_string()]);
    succeeded(&from_cfg);
    let from_cfg_stderr = String::from_utf8_lossy(&from_cfg.stderr);
    assert_eq!(
        from_cfg_stderr.matches("reused (identity equal)").count(),
        4,
        "expected all 4 units reused from config fields:\n{from_cfg_stderr}"
    );
    assert_eq!(
        configured_outputs(&fixture.root.join("out-cfg-resumed/report.json")),
        whole
    );
}

#[test]
fn contracts_and_configured_checkpoints_fail_closed_on_identity_mismatch_and_corruption() {
    let Some(driver) = clang() else {
        return;
    };

    // --- Part 1: `quirin-audit contracts` negative controls ---
    let cfix = ContractsFixture::new();
    let c_ckpt = cfix.root.join("checkpoints");
    let c_ckpt_arg = c_ckpt.display().to_string();

    // `--resume` without `--checkpoint-dir` refuses.
    refused(
        &cfix.run(&cfix.root.join("out-no-dir/report.json"), &["--resume"]),
        "--resume needs --checkpoint-dir DIR",
    );

    // Seed checkpoints.
    let c_base_report = cfix.root.join("out-base/report.json");
    succeeded(&cfix.run(&c_base_report, &["--checkpoint-dir", &c_ckpt_arg]));
    let c_base = contracts_outputs(&c_base_report);

    // Changed flag (`-D EXTRA=1`): every unit recomputes (`configuration differs`).
    let c_def_whole = cfix.root.join("out-def-whole/report.json");
    let c_def_resumed = cfix.root.join("out-def-resumed/report.json");
    succeeded(&cfix.run(&c_def_whole, &["-D", "EXTRA=1"]));
    let def_run = cfix.run(
        &c_def_resumed,
        &["-D", "EXTRA=1", "--checkpoint-dir", &c_ckpt_arg, "--resume"],
    );
    succeeded(&def_run);
    let def_stderr = String::from_utf8_lossy(&def_run.stderr);
    assert_eq!(
        def_stderr
            .matches("recomputed (configuration differs)")
            .count(),
        4,
        "expected all 4 units recomputed on -D change:\n{def_stderr}"
    );
    assert_eq!(
        contracts_outputs(&c_def_resumed),
        contracts_outputs(&c_def_whole)
    );

    // Restore base checkpoints, then corrupt one `.qo` file: fails closed and recomputes.
    succeeded(&cfix.run(&c_base_report, &["--checkpoint-dir", &c_ckpt_arg]));
    let c_qos = qo_files(&c_ckpt);
    let sample_contracts_qo = fs::read(&c_qos[0]).unwrap();
    fs::write(
        &c_qos[0],
        &sample_contracts_qo[..sample_contracts_qo.len() / 2],
    )
    .unwrap();
    let c_corrupt_report = cfix.root.join("out-corrupt/report.json");
    let corrupt_run = cfix.run(
        &c_corrupt_report,
        &["--checkpoint-dir", &c_ckpt_arg, "--resume"],
    );
    succeeded(&corrupt_run);
    let corrupt_stderr = String::from_utf8_lossy(&corrupt_run.stderr);
    assert_eq!(
        corrupt_stderr.matches("checkpoint refused:").count(),
        1,
        "expected 1 corrupted checkpoint refused:\n{corrupt_stderr}"
    );
    assert_eq!(
        corrupt_stderr.matches("reused (identity equal)").count(),
        3,
        "expected 3 intact checkpoints reused:\n{corrupt_stderr}"
    );
    assert_eq!(contracts_outputs(&c_corrupt_report), c_base);

    // Changed contract file: every unit recomputes (`contract set differs`).
    fs::write(cfix.root.join("contracts/heap.qv"), HEAP_ALT).unwrap();
    let c_contract_whole = cfix.root.join("out-contract-whole/report.json");
    let c_contract_resumed = cfix.root.join("out-contract-resumed/report.json");
    succeeded(&cfix.run(&c_contract_whole, &[]));
    let contract_run = cfix.run(
        &c_contract_resumed,
        &["--checkpoint-dir", &c_ckpt_arg, "--resume"],
    );
    succeeded(&contract_run);
    let contract_stderr = String::from_utf8_lossy(&contract_run.stderr);
    assert_eq!(
        contract_stderr
            .matches("recomputed (contract set differs)")
            .count(),
        4,
        "expected all 4 units recomputed on contract change:\n{contract_stderr}"
    );
    assert_eq!(
        contracts_outputs(&c_contract_resumed),
        contracts_outputs(&c_contract_whole)
    );

    // --- Part 2: `quirin-audit CONFIG.json` negative controls ---
    let kfix = ConfiguredFixture::new(&driver);
    let k_cfg = kfix.write_config("cfg.json", "out-base/report.json", json!({}));
    let k_ckpt = kfix.root.join("checkpoints");
    let k_ckpt_arg = k_ckpt.display().to_string();

    // `--resume` without `--checkpoint-dir` refuses.
    refused(
        &run_audit(&["--resume", &k_cfg.display().to_string()]),
        "--resume needs --checkpoint-dir DIR",
    );

    // Seed configured checkpoints.
    succeeded(&run_audit(&[
        &k_cfg.display().to_string(),
        "--checkpoint-dir",
        &k_ckpt_arg,
    ]));
    let k_base = configured_outputs(&kfix.root.join("out-base/report.json"));

    // Cross-route layout mismatch: overwrite one configured `.qo` with a `contracts` `.qo`.
    let k_qos = qo_files(&k_ckpt);
    fs::write(&k_qos[0], &sample_contracts_qo).unwrap();
    let k_cross_cfg = kfix.write_config("cross.json", "out-cross/report.json", json!({}));
    let cross_run = run_audit(&[
        &k_cross_cfg.display().to_string(),
        "--checkpoint-dir",
        &k_ckpt_arg,
        "--resume",
    ]);
    succeeded(&cross_run);
    let cross_stderr = String::from_utf8_lossy(&cross_run.stderr);
    assert_eq!(
        cross_stderr.matches("checkpoint refused:").count(),
        1,
        "expected cross-route `.qo` refused:\n{cross_stderr}"
    );
    assert_eq!(
        cross_stderr.matches("reused (identity equal)").count(),
        3,
        "expected 3 intact configured checkpoints reused:\n{cross_stderr}"
    );
    assert_eq!(
        configured_outputs(&kfix.root.join("out-cross/report.json")),
        k_base
    );

    // Changed contract file: every unit recomputes (`contract set differs`).
    fs::write(kfix.root.join("contracts/heap.qv"), HEAP_ALT).unwrap();
    let k_alt_whole = kfix.write_config("alt_whole.json", "out-alt-whole/report.json", json!({}));
    let k_alt_resumed =
        kfix.write_config("alt_resumed.json", "out-alt-resumed/report.json", json!({}));
    succeeded(&run_audit(&[&k_alt_whole.display().to_string()]));
    let k_contract_run = run_audit(&[
        &k_alt_resumed.display().to_string(),
        "--checkpoint-dir",
        &k_ckpt_arg,
        "--resume",
    ]);
    succeeded(&k_contract_run);
    let k_contract_stderr = String::from_utf8_lossy(&k_contract_run.stderr);
    assert_eq!(
        k_contract_stderr
            .matches("recomputed (contract set differs)")
            .count(),
        4,
        "expected all 4 configured units recomputed on contract change:\n{k_contract_stderr}"
    );
    assert_eq!(
        configured_outputs(&kfix.root.join("out-alt-resumed/report.json")),
        configured_outputs(&kfix.root.join("out-alt-whole/report.json"))
    );
}
