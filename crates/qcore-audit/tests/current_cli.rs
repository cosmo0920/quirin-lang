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

//! Card W44-QUIRIN-AUDIT-PROVIDERS: `quirin-audit current` end to end, with
//! contracts selected by provider crate on the command line, in a JSON
//! configuration, or both; the contracts-only mode; and the matching
//! `providers` / `mode` fields of the plain `quirin-audit CONFIG.json` route.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_contract::contract_loader::load_resource_contract_manifest_text;
use qcore_contract::profile_loader::sha256_hex;
use serde_json::{Value, json};

static NEXT: AtomicUsize = AtomicUsize::new(0);
static CLANG: OnceLock<Result<PathBuf, String>> = OnceLock::new();

/// The configured Clang, or `None` (and a skip) when none is available.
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
            eprintln!("skipping Clang-dependent current-audit test: {reason}");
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

const OTHER: &str = "module contract;\n\
extern fn close_handle(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n";

const SOURCE: &str = "unsigned char *alloc(void);\n\
void dispose(unsigned char *p);\n\
void subject(void) { unsigned char *p = alloc(); dispose(p); }\n";

/// The fixture's translation units: `unit.c` and five more, some of which
/// release on one path only, so a parallel fold has distinct rows to order.
fn units() -> Vec<(String, String)> {
    let mut units = vec![("src/unit.c".to_owned(), SOURCE.to_owned())];
    for index in 0..5 {
        units.push((
            format!("src/extra_{index}.c"),
            format!(
                "unsigned char *alloc(void);\nvoid dispose(unsigned char *p);\n\
                 void extra_{index}(int c) {{ unsigned char *p = alloc(); if (c > {index}) dispose(p); }}\n"
            ),
        ));
    }
    units
}

struct Fixture(PathBuf);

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

impl Fixture {
    /// A committed checkout, a source profile (whose declared manifest is
    /// `profile_manifest`), a two-crate load path and a Clang database whose
    /// driver is `driver`.
    fn new(driver: &Path, profile_manifest: bool) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-current-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let checkout = root.join("checkout");
        fs::create_dir_all(checkout.join("src")).unwrap();
        for (path, text) in units() {
            fs::write(checkout.join(path), text).unwrap();
        }
        git(&checkout, &["init", "--quiet"]);
        git(&checkout, &["add", "src"]);
        git(
            &checkout,
            &[
                "-c",
                "user.name=Audit Fixture",
                "-c",
                "user.email=audit@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "Current fixture",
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
        for (krate, module, text) in [
            ("quirin-provider-alpha", "alpha/heap.qcore", HEAP),
            ("qcore-provider-beta", "beta/other.qcore", OTHER),
        ] {
            let path = root
                .join("providers")
                .join(krate)
                .join("contracts")
                .join(module);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fs::write(
            root.join("providers/contract-load-path.json"),
            serde_json::to_string_pretty(&json!({"schema_version": 1, "crates": [
                {"name": "qcore-provider-beta", "namespace": "beta", "version": "0.2.0",
                 "contracts": "qcore-provider-beta/contracts",
                 "dependencies": ["quirin-provider-alpha"], "modules": ["beta/other.qcore"],
                 "published": {}, "resource_view": ["beta/other.qcore"]},
                {"name": "quirin-provider-alpha", "namespace": "alpha", "version": "0.1.0",
                 "contracts": "quirin-provider-alpha/contracts", "dependencies": [],
                 "modules": ["alpha/heap.qcore"], "published": {},
                 "resource_view": ["alpha/heap.qcore"]},
            ]}))
            .unwrap(),
        )
        .unwrap();
        fs::write(root.join("heap.qcore"), HEAP).unwrap();
        fs::write(
            root.join("contracts.json"),
            json!({"schema_version": 1, "modules": ["heap.qcore"]}).to_string(),
        )
        .unwrap();
        let profile = root.join("profiles/sample");
        fs::create_dir_all(&profile).unwrap();
        let library = json!({
            "pin":"sample", "source_roots":[{"root":"src","selection":"top_level"}],
            "audited_files": units().iter().map(|(path, text)| json!({"path": path, "sha256": sha256_hex(text.as_bytes())})).collect::<Vec<_>>(),
            "source_witnesses":[], "permitted_mechanisms":[], "operation_summaries":{},
            "api_dispositions":{}, "accepted_builds":[], "required_evidence":[], "typed_import":null,
            "callback_summaries":{}, "boolean_field_models":[], "provider":null,
        });
        fs::write(profile.join("profile.json"), json!({
            "schema_version":1, "source_set":"sample",
            "pins":{"sample":{"git_commit":commit,"clean_paths":[],"description":"current fixture"}},
            "libraries":{"sample":library},
            "resource_contract_manifest": if profile_manifest { json!("../../contracts.json") } else { Value::Null },
            "provider_manifests":[],
        }).to_string()).unwrap();
        fs::write(
            profile.join("audit.json"),
            json!({"schema_version":1,"libraries":[{"library":"sample","label":null}]}).to_string(),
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
        Self(root)
    }

    /// The fixed arguments of every run, writing into `out/`.
    fn base_args(&self, out: &str) -> Vec<String> {
        [
            "--checkout",
            "checkout",
            "--profile-directory",
            "profiles/sample",
            "--compile-database",
            "compile_commands.json",
            "--report",
            &format!("{out}/report.json"),
            "--jobs",
            "1",
        ]
        .iter()
        .map(|value| (*value).to_owned())
        .collect()
    }

    fn config(&self, name: &str, value: &Value) -> String {
        fs::write(
            self.0.join(name),
            serde_json::to_string_pretty(value).unwrap(),
        )
        .unwrap();
        name.to_owned()
    }

    fn run(&self, args: &[String]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&self.0)
            .arg("current")
            .args(args)
            .output()
            .unwrap()
    }

    fn read(&self, path: &str) -> Value {
        serde_json::from_slice(&fs::read(self.0.join(path)).unwrap()).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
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

#[test]
fn command_line_configuration_and_both_forms_produce_the_same_run() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let providers = strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "quirin-provider-alpha",
    ]);
    // Command line only.
    let mut args = fixture.base_args("cli");
    args.extend(providers.clone());
    succeeded(&fixture.run(&args));
    // Configuration only: the same settings, relative to the configuration.
    let config = fixture.config(
        "current.json",
        &json!({
            "schema_version": 1, "checkout": "checkout", "profile_directory": "profiles/sample",
            "compile_database": "compile_commands.json", "report": "config/report.json",
            "load_path": "providers/contract-load-path.json",
            "providers": ["quirin-provider-alpha"], "jobs": 1,
        }),
    );
    succeeded(&fixture.run(&strings(&["--config", &config])));
    // Both, declaring the same selection in two spellings.
    let both = fixture.config(
        "both.json",
        &json!({
            "schema_version": 1, "load_path": "providers/contract-load-path.json",
            "providers": ["quirin-provider-alpha:alpha/heap.qcore"],
        }),
    );
    let mut args = fixture.base_args("both");
    args.extend(providers);
    args.extend(strings(&["--config", &both]));
    succeeded(&fixture.run(&args));

    let report = fs::read(fixture.0.join("cli/report.json")).unwrap();
    assert_eq!(
        fs::read(fixture.0.join("config/report.json")).unwrap(),
        report
    );
    assert_eq!(
        fs::read(fixture.0.join("both/report.json")).unwrap(),
        report
    );
    let mut sidecars = Vec::new();
    for (out, sources) in [
        ("cli", json!(["command_line"])),
        ("config", json!(["configuration"])),
        ("both", json!(["command_line", "configuration"])),
    ] {
        let mut sidecar = fixture.read(&format!("{out}/report.contracts.json"));
        assert_eq!(sidecar["provider_selection"]["sources"], sources, "{out}");
        sidecar["provider_selection"]["sources"] = Value::Null;
        sidecars.push(sidecar);
    }
    assert_eq!(sidecars[0], sidecars[1]);
    assert_eq!(sidecars[0], sidecars[2]);
    let units = fixture.read("cli/report.json")["units"].clone();
    assert_eq!(units.as_array().unwrap().len(), 6);
}

/// Card RULE-SWITCH-ENTRY-POINTS: `current` with a report records the
/// effective switch list in every component (`rule_set.off`) and in
/// `invocation.json`; without a report, where nothing would record it, it
/// refuses a non-empty list before any unit is analysed.
#[test]
fn a_switch_list_is_recorded_in_components_and_invocation_or_refused_without_a_report() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let run = |list: &str, args: &[String]| {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&fixture.0)
            .arg("current")
            .args(args)
            .env("QCORE_GATEWAY_RULES_OFF", list)
            .output()
            .unwrap()
    };
    let providers = strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "quirin-provider-alpha",
    ]);
    let mut args = fixture.base_args("switched");
    args.extend(providers.clone());
    succeeded(&run("35", &args));
    let sidecar: qcore_schemas::composition::ComponentSidecar =
        serde_json::from_value(fixture.read("switched/report.components.json")).unwrap();
    let recorded = sidecar
        .contribution
        .components()
        .map(|component| component.provenance.rule_set.off.clone())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        recorded,
        std::collections::BTreeSet::from([std::collections::BTreeSet::from(["35".to_owned()])])
    );
    let invocation = fixture.read("switched/report.invocation.json");
    assert_eq!(invocation["environment"]["QCORE_GATEWAY_RULES_OFF"], "35");
    assert_eq!(invocation["gateway_rules_off"], json!(["35"]));
    // Without a report nothing records the list.
    let mut unreported = strings(&[
        "--checkout",
        "checkout",
        "--profile-directory",
        "profiles/sample",
        "--compile-database",
        "compile_commands.json",
        "--jobs",
        "1",
    ]);
    unreported.extend(providers);
    let output = run("35", &unreported);
    refused(
        &output,
        "quirin-audit current without a report does not record the gateway rule set",
    );
    assert!(output.stdout.is_empty(), "nothing was analysed");
    succeeded(&run("", &unreported));
}

#[test]
fn conflicting_forms_refuse_instead_of_merging() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let other = fixture.config(
        "other.json",
        &json!({
            "schema_version": 1, "load_path": "providers/contract-load-path.json",
            "providers": ["qcore-provider-beta"],
        }),
    );
    let mut args = fixture.base_args("out");
    args.extend(strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "quirin-provider-alpha",
        "--config",
        &other,
    ]));
    refused(&fixture.run(&args), "provider selection conflict");
    assert!(!fixture.0.join("out/report.json").exists());
    // Any other setting given twice with different values refuses too.
    let checkout = fixture.config(
        "checkout.json",
        &json!({"schema_version": 1, "checkout": "elsewhere"}),
    );
    let mut args = fixture.base_args("out");
    args.extend(strings(&["--config", &checkout]));
    refused(&fixture.run(&args), "`checkout` conflicts");
}

#[test]
fn an_unknown_provider_refuses_before_any_report() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let mut args = fixture.base_args("out");
    args.extend(strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "quirin-provider-omega",
    ]));
    refused(
        &fixture.run(&args),
        "unknown provider `quirin-provider-omega`",
    );
    assert!(!fixture.0.join("out").exists());
}

#[test]
fn contract_sources_are_one_declaration_and_there_is_no_default_provider_set() {
    let Some(clang) = clang() else { return };
    // No selection, no manifest, and a profile that declares none.
    let bare = Fixture::new(&clang, false);
    refused(
        &bare.run(&bare.base_args("out")),
        "no resource contracts selected",
    );
    // A selection and an explicit manifest are two declarations of one input.
    let fixture = Fixture::new(&clang, true);
    let mut args = fixture.base_args("out");
    args.extend(strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "quirin-provider-alpha",
        "--contract-manifest",
        "contracts.json",
    ]));
    refused(&fixture.run(&args), "two declarations of one input");
    // A load path or a guard without a selection has nothing to act on.
    let mut args = fixture.base_args("out");
    args.extend(strings(&[
        "--load-path",
        "providers/contract-load-path.json",
    ]));
    refused(&fixture.run(&args), "no provider is selected");
    // An explicit manifest alone, and the profile's default alone, both run.
    let mut args = fixture.base_args("manifest");
    args.extend(strings(&["--contract-manifest", "contracts.json"]));
    succeeded(&fixture.run(&args));
    succeeded(&fixture.run(&fixture.base_args("default")));
    // One manifest file reached by two spellings: the same verdicts; the
    // file-path contract keys (and so the digests) name the spelling used.
    assert_eq!(
        fixture.read("manifest/report.json")["units"][0]["status"],
        fixture.read("default/report.json")["units"][0]["status"]
    );
    assert_eq!(
        fixture.read("default/report.contracts.json")["contract_manifest"],
        fs::read_to_string(fixture.0.join("contracts.json")).unwrap()
    );
    assert!(fixture.read("default/report.contracts.json")["provider_selection"].is_null());
}

#[test]
fn the_sidecar_reproduces_the_provider_selection() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let mut args = fixture.base_args("out");
    args.extend(strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "qcore-provider-beta",
        "--provider",
        "quirin-provider-alpha:alpha/heap.qcore",
    ]));
    succeeded(&fixture.run(&args));
    let sidecar = fixture.read("out/report.contracts.json");
    let selection = &sidecar["provider_selection"];
    assert_eq!(
        selection["entries"],
        json!([
            "qcore-provider-beta",
            "quirin-provider-alpha:alpha/heap.qcore"
        ])
    );
    // The CLI resolves relative arguments against current_dir(), which resolves
    // temp-directory symlinks (e.g. /var -> /private/var on macOS). Preserve the
    // declared manifest suffix: only the working-directory root is canonical.
    #[cfg(not(windows))]
    let root = fixture.0.canonicalize().unwrap();
    // On Windows, GetCurrentDirectoryW returns the directory as the child was
    // started in it: the fixture's own spelling, which keeps an 8.3 short name
    // from %TEMP% (`RUNNER~1` on the CI runner), while canonicalize() returns
    // a verbatim long-name path whose join() collapses the `../..` suffix.
    #[cfg(windows)]
    let root = fixture.0.clone();
    assert_eq!(
        selection["profile_contract_manifest"]["path"],
        // Joined a component at a time: the CLI normalises the profile directory
        // it was given, so on Windows it is spelled with the platform separator.
        json!(
            root.join("profiles")
                .join("sample")
                .join("../../contracts.json")
        )
    );
    // Names, versions, roles and the closure.
    let crates = selection["crates"].as_array().unwrap();
    assert_eq!(crates.len(), 2);
    assert_eq!(crates[0]["name"], "qcore-provider-beta");
    assert_eq!(crates[0]["version"], "0.2.0");
    assert_eq!(crates[0]["dependencies"], json!(["quirin-provider-alpha"]));
    assert_eq!(crates[1]["name"], "quirin-provider-alpha");
    assert_eq!(crates[1]["role"], "selected");
    // Module digests are the files' digests.
    for module in selection["modules"].as_array().unwrap() {
        let path = fixture
            .0
            .join("providers")
            .join(module["crate"].as_str().unwrap())
            .join("contracts")
            .join(module["module"].as_str().unwrap());
        assert_eq!(module["sha256"], sha256_hex(&fs::read(path).unwrap()));
    }
    assert_eq!(
        selection["load_path_sha256"],
        sha256_hex(&fs::read(fixture.0.join("providers/contract-load-path.json")).unwrap())
    );
    // The recorded manifest, placed where the selection places it, reloads
    // exactly the recorded contract texts.
    let text = sidecar["contract_manifest"].as_str().unwrap();
    assert_eq!(
        selection["lowered_manifest_sha256"],
        sha256_hex(text.as_bytes())
    );
    let load_path = PathBuf::from(selection["load_path"].as_str().unwrap());
    let reloaded = load_resource_contract_manifest_text(
        &load_path
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("provider-selection.json"),
        text,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(reloaded.source_assumptions()).unwrap(),
        sidecar["contracts"]
    );
    // And the invocation record carries what the retired preparation wrapper
    // recorded: command, databases, jobs, profile, compiler and environment.
    let invocation = fixture.read("out/report.invocation.json");
    assert_eq!(invocation["tool"], "quirin-audit current");
    assert_eq!(invocation["argv"][1], "current");
    assert_eq!(
        invocation["compile_database_sha256"],
        sha256_hex(&fs::read(fixture.0.join("compile_commands.json")).unwrap())
    );
    assert_eq!(invocation["contracts"]["source"], "providers");
    assert_eq!(invocation["jobs"]["requested"], 1);
    assert!(invocation["clang"]["program"].is_string());
    assert!(invocation["source_revision"].as_str().unwrap().len() == 40);
    // Card FQ-63: the record binds the report beside it by digest, which a
    // subcommand's `--audit-report` trust check reads.
    assert_eq!(
        invocation["report_sha256"],
        sha256_hex(&fs::read(fixture.0.join("out/report.json")).unwrap())
    );
}

#[test]
fn contracts_only_records_its_mode_and_changes_nothing_else() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let selection = strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "quirin-provider-alpha",
    ]);
    let mut args = fixture.base_args("configured");
    args.extend(selection.clone());
    succeeded(&fixture.run(&args));
    let only = fixture.config(
        "only.json",
        &json!({"schema_version": 1, "mode": "contracts-only"}),
    );
    let mut args = fixture.base_args("only");
    args.extend(selection);
    args.extend(strings(&["--config", &only]));
    let output = fixture.run(&args);
    succeeded(&output);
    assert!(String::from_utf8_lossy(&output.stdout).contains("evidence: contracts-only"));
    let mut report = fixture.read("only/report.json");
    let evidence = report["evidence"].clone();
    assert_eq!(evidence["mode"], "contracts-only");
    let modules = evidence["contract_modules"].as_array().unwrap();
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0]["sha256"], sha256_hex(HEAP.as_bytes()));
    assert_eq!(evidence["excluded"].as_array().unwrap().len(), 5);
    report.as_object_mut().unwrap().remove("evidence");
    assert_eq!(report, fixture.read("configured/report.json"));
    let mut sidecar = fixture.read("only/report.contracts.json");
    assert_eq!(sidecar["evidence"], evidence);
    sidecar.as_object_mut().unwrap().remove("evidence");
    assert_eq!(sidecar, fixture.read("configured/report.contracts.json"));
    // The flag and the configuration field are one setting.
    let mut args = fixture.base_args("flag");
    args.extend(strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "quirin-provider-alpha",
        "--contracts-only",
    ]));
    succeeded(&fixture.run(&args));
    assert_eq!(
        fs::read(fixture.0.join("flag/report.json")).unwrap(),
        fs::read(fixture.0.join("only/report.json")).unwrap()
    );
}

/// Card W44-PROVIDER-RESOURCE-VIEW, the user's definition: contracts only
/// loads all contracts. With no selection and no explicit manifest a
/// contracts-only run selects every load-path crate whole (its resource
/// view), recorded as `"selection": "all-loaded"`; an explicit selection or
/// manifest narrows it; the full mode is unchanged.
#[test]
fn contracts_only_without_a_selection_loads_all_contracts() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let load_path = strings(&["--load-path", "providers/contract-load-path.json"]);
    // The command line.
    let mut args = fixture.base_args("all");
    args.extend(load_path.clone());
    args.push("--contracts-only".into());
    succeeded(&fixture.run(&args));
    let sidecar = fixture.read("all/report.contracts.json");
    let selection = &sidecar["provider_selection"];
    assert_eq!(selection["selection"], "all-loaded");
    assert_eq!(selection["sources"], json!(["default"]));
    assert!(
        selection["profile_contract_manifest"]["role"]
            .as_str()
            .unwrap()
            .contains("loads all contracts")
    );
    assert_eq!(
        selection["entries"],
        json!(["qcore-provider-beta", "quirin-provider-alpha"])
    );
    assert_eq!(
        selection["modules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|module| module["module"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["beta/other.qcore", "alpha/heap.qcore"]
    );
    let invocation = fixture.read("all/report.invocation.json");
    assert_eq!(invocation["contracts"]["selection"], "all-loaded");
    assert_eq!(invocation["contracts"]["source"], "providers");
    assert_eq!(invocation["mode"], "contracts-only");
    // The same crates named explicitly: the same report, byte for byte.
    let mut args = fixture.base_args("named");
    args.extend(load_path.clone());
    args.extend(strings(&[
        "--provider",
        "qcore-provider-beta",
        "--provider",
        "quirin-provider-alpha",
        "--contracts-only",
    ]));
    succeeded(&fixture.run(&args));
    assert_eq!(
        fs::read(fixture.0.join("all/report.json")).unwrap(),
        fs::read(fixture.0.join("named/report.json")).unwrap()
    );
    let named = fixture.read("named/report.contracts.json");
    assert_eq!(named["provider_selection"]["selection"], "explicit");
    assert_eq!(
        fixture.read("named/report.invocation.json")["contracts"]["selection"],
        "explicit"
    );
    assert_eq!(named["contract_manifest"], sidecar["contract_manifest"]);
    assert_eq!(named["contracts"], sidecar["contracts"]);
    // The configuration form is the same run.
    let config = fixture.config(
        "all.json",
        &json!({"schema_version": 1, "mode": "contracts-only",
                "load_path": "providers/contract-load-path.json"}),
    );
    let mut args = fixture.base_args("json");
    args.extend(strings(&["--config", &config]));
    succeeded(&fixture.run(&args));
    assert_eq!(
        fs::read(fixture.0.join("json/report.json")).unwrap(),
        fs::read(fixture.0.join("all/report.json")).unwrap()
    );
    assert_eq!(
        fixture.read("json/report.contracts.json")["provider_selection"]["selection"],
        "all-loaded"
    );
    // An explicit selection narrows it.
    let mut args = fixture.base_args("narrow");
    args.extend(load_path.clone());
    args.extend(strings(&[
        "--provider",
        "quirin-provider-alpha",
        "--contracts-only",
    ]));
    succeeded(&fixture.run(&args));
    let narrow = fixture.read("narrow/report.contracts.json");
    assert_eq!(narrow["provider_selection"]["selection"], "explicit");
    assert_eq!(narrow["contracts"].as_object().unwrap().len(), 1);
    // So does an explicit manifest.
    let mut args = fixture.base_args("manifest");
    args.extend(strings(&[
        "--contract-manifest",
        "contracts.json",
        "--contracts-only",
    ]));
    succeeded(&fixture.run(&args));
    assert!(fixture.read("manifest/report.contracts.json")["provider_selection"].is_null());
    assert!(fixture.read("manifest/report.invocation.json")["contracts"]["selection"].is_null());
    // Without the load path there is nothing to load all of; the profile's
    // default manifest is not a silent substitute.
    let mut args = fixture.base_args("bare");
    args.push("--contracts-only".into());
    refused(
        &fixture.run(&args),
        "loads every crate's resource view on the contract load path",
    );
    // The guard refuses the all-loaded set rather than narrowing it.
    let mut args = fixture.base_args("guarded");
    args.extend(load_path.clone());
    args.extend(strings(&["--contracts-only", "--quirin-providers-only"]));
    refused(
        &fixture.run(&args),
        "--quirin-providers-only refuses `qcore-provider-beta`",
    );
    // The full mode is unchanged: a load path without a selection refuses,
    // and with none the profile's manifest is read, with no selection.
    let mut args = fixture.base_args("full");
    args.extend(load_path);
    refused(&fixture.run(&args), "no provider is selected");
    succeeded(&fixture.run(&fixture.base_args("default")));
    assert!(fixture.read("default/report.contracts.json")["provider_selection"].is_null());
    assert!(fixture.read("default/report.invocation.json")["contracts"]["selection"].is_null());
    // The plain route: the same default, the same refusal without a load path.
    let plain = |name: &str, load_path: bool| {
        let mut config = json!({
            "schema_version": 1, "profile_directory": "profiles/sample", "checkout": "checkout",
            "compile_database": "compile_commands.json", "libraries": ["sample"],
            "report": format!("{name}/report.json"), "source_revision_policy": "checkout_head",
            "mode": "contracts-only",
        });
        if load_path {
            config["load_path"] = json!("providers/contract-load-path.json");
        }
        let config = fixture.config(&format!("{name}.json"), &config);
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .arg(fixture.0.join(config))
            .output()
            .unwrap()
    };
    succeeded(&plain("plain", true));
    assert_eq!(
        fixture.read("plain/report.assumptions.json")["provider_selection"]["selection"],
        "all-loaded"
    );
    assert_eq!(
        fixture.read("plain/report.invocation.json")["contracts"]["selection"],
        "all-loaded"
    );
    refused(
        &plain("plain-bare", false),
        "loads every crate's resource view on the contract load path",
    );
}

#[test]
fn the_quirin_providers_only_guard_refuses_a_qcore_provider_closure() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let mut args = fixture.base_args("guarded");
    args.extend(strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "qcore-provider-beta",
        "--quirin-providers-only",
    ]));
    refused(
        &fixture.run(&args),
        "--quirin-providers-only refuses `qcore-provider-beta`",
    );
    let mut args = fixture.base_args("quirin");
    args.extend(strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "quirin-provider-alpha",
        "--quirin-providers-only",
    ]));
    succeeded(&fixture.run(&args));
    assert_eq!(
        fixture.read("quirin/report.contracts.json")["provider_selection"]["quirin_providers_only"],
        true
    );
    // Without a selection the guard has nothing to guard.
    let mut args = fixture.base_args("none");
    args.push("--quirin-providers-only".into());
    refused(&fixture.run(&args), "guards a provider selection");
}

#[test]
fn a_substituted_compiler_refuses_with_the_replacement_instructions() {
    let Some(_) = clang() else { return };
    // An existing non-Clang executable reaches driver validation on every OS.
    let other = std::env::current_exe().unwrap();
    let fixture = Fixture::new(&other, true);
    let output = fixture.run(&fixture.base_args("out"));
    refused(&output, "audit requires the configured Clang executable");
    refused(&output, "quirin-audit current");
    assert!(!fixture.0.join("out/report.json").exists());
}

#[test]
fn a_current_configuration_naming_process_evidence_refuses() {
    let fixture = Fixture(std::env::temp_dir().join(format!(
        "qcore-current-cli-mixed-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    fs::create_dir_all(&fixture.0).unwrap();
    for (name, key) in [
        ("packages.json", "packages"),
        ("source.json", "source_contracts"),
    ] {
        let config = fixture.config(
            name,
            &json!({"schema_version": 1, "mode": "contracts-only", key: ["x"]}),
        );
        refused(
            &fixture.run(&strings(&["--config", &config])),
            "admits no process packages or source-contract checks",
        );
    }
}

#[test]
fn the_plain_route_takes_providers_and_refuses_contracts_only_source_contracts() {
    // The refusal needs no Clang: it precedes every input.
    let fixture = Fixture(std::env::temp_dir().join(format!(
        "qcore-current-cli-plain-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    fs::create_dir_all(&fixture.0).unwrap();
    let config = fixture.config(
        "audit.json",
        &json!({
            "schema_version": 1, "profile_directory": "profiles/sample", "checkout": "checkout",
            "compile_database": "compile_commands.json", "libraries": ["sample"],
            "report": "out/report.json", "mode": "contracts-only",
            "source_contracts": {"configuration": "sc.json", "source_rules": "rules.qcore",
                                 "libraries": [{"library": "sample", "source_root": "src"}]},
        }),
    );
    let output = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .arg(fixture.0.join(config))
        .output()
        .unwrap();
    refused(
        &output,
        "a contracts-only audit admits no source-contract checks",
    );

    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let config = fixture.config(
        "audit.json",
        &json!({
            "schema_version": 1, "profile_directory": "profiles/sample", "checkout": "checkout",
            "compile_database": "compile_commands.json", "libraries": ["sample"],
            "report": "out/report.json", "source_revision_policy": "checkout_head",
            "load_path": "providers/contract-load-path.json",
            "providers": ["quirin-provider-alpha"], "mode": "contracts-only",
        }),
    );
    let output = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .arg(fixture.0.join(config))
        .output()
        .unwrap();
    succeeded(&output);
    let report = fixture.read("out/report.json");
    assert_eq!(report["evidence"]["mode"], "contracts-only");
    let sidecar = fixture.read("out/report.assumptions.json");
    assert_eq!(
        sidecar["provider_selection"]["sources"],
        json!(["configuration"])
    );
    assert!(
        sidecar["provider_selection"]["profile_contract_manifest"]["role"]
            .as_str()
            .unwrap()
            .contains("supersedes")
    );
    assert_eq!(sidecar["evidence"], report["evidence"]);
}

/// The budget changes scheduling provenance only, preserving all report bytes.
#[test]
fn a_memory_planning_budget_caps_jobs_and_preserves_the_complete_selection() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    for (out, budget) in [("budget-baseline", None), ("budget-limited", Some("7168"))] {
        let mut args = fixture.base_args(out);
        let job = args.iter().position(|arg| arg == "--jobs").unwrap();
        args[job + 1] = if budget.is_some() { "8" } else { "1" }.into();
        args.extend(strings(&[
            "--load-path",
            "providers/contract-load-path.json",
            "--provider",
            "quirin-provider-alpha",
        ]));
        if let Some(budget) = budget {
            args.extend(strings(&["--memory-budget-mib", budget]));
        }
        succeeded(
            &Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
                .current_dir(&fixture.0)
                .arg("current")
                .args(args)
                .output()
                .unwrap(),
        );
    }
    let invocation = fixture.read("budget-limited/report.invocation.json");
    assert_eq!(invocation["jobs"]["requested"], 8);
    assert_eq!(invocation["jobs"]["effective"], 3);
    assert_eq!(invocation["jobs"]["memory_limit_enforced"], false);
    assert_eq!(
        fixture.read("budget-limited/report.json")["units"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    for name in ["report.json", "report.contracts.json"] {
        assert_eq!(
            fs::read(fixture.0.join("budget-baseline").join(name)).unwrap(),
            fs::read(fixture.0.join("budget-limited").join(name)).unwrap()
        );
    }
}

/// The job count: `--jobs` over the configuration's `jobs` over
/// QCORE_AUDIT_JOBS; one job is the sequential loop, and every output but the
/// invocation record is byte-identical at any count, on both routes.
#[test]
fn jobs_resolve_by_precedence_and_never_change_an_output() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let selection = strings(&[
        "--load-path",
        "providers/contract-load-path.json",
        "--provider",
        "quirin-provider-alpha",
    ]);
    let config = fixture.config(
        "jobs.json",
        &json!({"schema_version": 1, "jobs": 3, "mode": "contracts-only"}),
    );
    let run = |out: &str, flag: Option<&str>, environment: Option<&str>| {
        let mut args: Vec<String> = fixture
            .base_args(out)
            .into_iter()
            .filter(|argument| argument != "--jobs" && argument != "1")
            .collect();
        args.extend(selection.clone());
        args.extend(strings(&["--config", &config]));
        if let Some(flag) = flag {
            args.extend(strings(&["--jobs", flag]));
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_quirin-audit"));
        command.current_dir(&fixture.0).arg("current").args(&args);
        command.env_remove("QCORE_AUDIT_JOBS");
        if let Some(value) = environment {
            command.env("QCORE_AUDIT_JOBS", value);
        }
        succeeded(&command.output().unwrap());
        fixture.read(&format!("{out}/report.invocation.json"))["jobs"].clone()
    };
    assert_eq!(
        run("flag", Some("1"), Some("5")),
        json!({"requested": 1, "effective": 1, "source": "command_line"})
    );
    assert_eq!(
        run("config", None, Some("5")),
        json!({"requested": 3, "effective": 3, "source": "configuration"})
    );
    assert_eq!(
        run("wide", Some("6"), None),
        json!({"requested": 6, "effective": 6, "source": "command_line"})
    );
    for name in ["report.json", "report.contracts.json"] {
        let sequential = fs::read(fixture.0.join("flag").join(name)).unwrap();
        assert_eq!(
            fs::read(fixture.0.join("config").join(name)).unwrap(),
            sequential,
            "{name}"
        );
        assert_eq!(
            fs::read(fixture.0.join("wide").join(name)).unwrap(),
            sequential,
            "{name}"
        );
    }
    assert_eq!(
        fixture.read("wide/report.json")["units"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    // The environment applies when neither the flag nor the configuration does.
    let bare = fixture.config("bare.json", &json!({"schema_version": 1}));
    let mut args: Vec<String> = fixture
        .base_args("environment")
        .into_iter()
        .filter(|argument| argument != "--jobs" && argument != "1")
        .collect();
    args.extend(selection.clone());
    args.extend(strings(&["--config", &bare]));
    let output = Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
        .current_dir(&fixture.0)
        .arg("current")
        .args(&args)
        .env("QCORE_AUDIT_JOBS", "2")
        .output()
        .unwrap();
    succeeded(&output);
    assert_eq!(
        fixture.read("environment/report.invocation.json")["jobs"],
        json!({"requested": 2, "effective": 2, "source": "environment"})
    );
    // A zero in the configuration is an error, not a fallback.
    let zero = fixture.config("zero.json", &json!({"schema_version": 1, "jobs": 0}));
    let mut args = fixture.base_args("zero");
    args.retain(|argument| argument != "--jobs" && argument != "1");
    args.extend(selection.clone());
    args.extend(strings(&["--config", &zero]));
    refused(&fixture.run(&args), "positive integer");

    // The plain route: the same fold, the same precedence.
    let plain = |out: &str, jobs_field: Option<usize>, flag: Option<&str>| {
        let mut value = json!({
            "schema_version": 1, "profile_directory": "profiles/sample", "checkout": "checkout",
            "compile_database": "compile_commands.json", "libraries": ["sample"],
            "report": format!("{out}/report.json"), "source_revision_policy": "checkout_head",
            "load_path": "providers/contract-load-path.json",
            "providers": ["quirin-provider-alpha"],
        });
        if let Some(jobs) = jobs_field {
            value["jobs"] = json!(jobs);
        }
        let config = fixture.config(&format!("{out}.json"), &value);
        let mut command = Command::new(env!("CARGO_BIN_EXE_quirin-audit"));
        command
            .current_dir(&fixture.0)
            .env_remove("QCORE_AUDIT_JOBS");
        if let Some(flag) = flag {
            command.args(["--jobs", flag]);
        }
        succeeded(&command.arg(fixture.0.join(config)).output().unwrap());
        fixture.read(&format!("{out}/report.invocation.json"))["jobs"].clone()
    };
    assert_eq!(
        plain("plain1", Some(4), Some("1")),
        json!({"requested": 1, "effective": 1, "source": "command_line"})
    );
    assert_eq!(
        plain("plain4", Some(4), None),
        json!({"requested": 4, "effective": 4, "source": "configuration"})
    );
    for name in ["report.json", "report.assumptions.json"] {
        assert_eq!(
            fs::read(fixture.0.join("plain1").join(name)).unwrap(),
            fs::read(fixture.0.join("plain4").join(name)).unwrap(),
            "{name}"
        );
    }
    assert_eq!(
        fixture.read("plain4/report.json")["units"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
}

/// Card W45-FB-SYSTEM-SELECTION: `--selection FILE` replaces the profile's
/// `audit.json` groups with exact files, in the selection's order; a selected
/// file the database does not compile, or the checkout does not hold, stays in
/// the denominator as one environment `Unknown` unit; both sidecars name the
/// selection; and a unit keeps its configuration identity under either route.
#[test]
fn an_explicit_selection_keeps_every_selected_file_in_the_denominator() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    // A committed source the database never compiles.
    let checkout = fixture.0.join("checkout");
    fs::create_dir_all(checkout.join("plugins/p")).unwrap();
    fs::write(
        checkout.join("plugins/p/unbuilt.c"),
        "int unbuilt_one(void) { return 1; }\nint unbuilt_two(void) { return 2; }\n",
    )
    .unwrap();
    git(&checkout, &["add", "plugins"]);
    git(
        &checkout,
        &[
            "-c",
            "user.name=Audit Fixture",
            "-c",
            "user.email=audit@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "Unbuilt plugin",
        ],
    );
    let selection = fixture.config(
        "selection.json",
        &json!({"schema_version": 1, "name": "slice", "groups": [{
            "library": "sample", "label": "sample-slice",
            "files": ["src/extra_3.c", "plugins/p/unbuilt.c", "src/unit.c", "src/missing.c"],
        }]}),
    );
    let mut args = fixture.base_args("selected");
    args.extend(strings(&["--selection", &selection]));
    let output = fixture.run(&args);
    succeeded(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("slice "), "{stdout}");
    assert!(
        stdout.contains("3 source file(s), 4 configuration(s)"),
        "{stdout}"
    );
    let report = fixture.read("selected/report.json");
    let units = report["units"].as_array().unwrap();
    let files: Vec<&str> = units
        .iter()
        .map(|unit| unit["file"].as_str().unwrap())
        .collect();
    assert_eq!(
        files,
        [
            "src/extra_3.c",
            "plugins/p/unbuilt.c",
            "src/unit.c",
            "src/missing.c"
        ]
    );
    assert!(units.iter().all(|unit| unit["library"] == "sample-slice"));
    let unbuilt = &units[1];
    assert_eq!(unbuilt["status"], "Unknown");
    assert_eq!(unbuilt["reason_code"], "environment-unavailable");
    assert!(
        unbuilt["reason"]
            .as_str()
            .unwrap()
            .contains("no compilation database record")
    );
    assert_eq!(
        unbuilt["not_projected"],
        json!(["unbuilt_one", "unbuilt_two"])
    );
    assert_eq!(
        unbuilt["compile_configuration"]["compile_record"],
        Value::Null
    );
    let missing = &units[3];
    assert_eq!(missing["status"], "Unknown");
    assert_eq!(missing["reason_code"], "environment-unavailable");
    assert!(
        missing["reason"]
            .as_str()
            .unwrap()
            .contains("absent from the checkout")
    );
    assert_eq!(missing["source_functions"], json!([]));
    // Both sidecars name the selection by path, digest and contents.
    let digest = sha256_hex(&fs::read(fixture.0.join(&selection)).unwrap());
    for sidecar in [
        fixture.read("selected/report.invocation.json")["selection"].clone(),
        fixture.read("selected/report.contracts.json")["unit_selection"].clone(),
    ] {
        assert_eq!(sidecar["sha256"], json!(digest));
        assert_eq!(sidecar["name"], "slice");
        assert_eq!(sidecar["groups"][0]["files"][1], "plugins/p/unbuilt.c");
    }
    // The profile's own groups: no selection record, and the same unit
    // analysed with the same configuration identity under either route.
    succeeded(&fixture.run(&fixture.base_args("profile")));
    assert!(
        fixture.read("profile/report.invocation.json")["selection"].is_null()
            && fixture.read("profile/report.contracts.json")["unit_selection"].is_null()
    );
    let profile = fixture.read("profile/report.json");
    let mut profile_unit = profile["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|unit| unit["file"] == "src/unit.c")
        .unwrap()
        .clone();
    let mut selected_unit = units[2].clone();
    assert_eq!(profile_unit["library"], "sample");
    selected_unit["library"] = json!("sample");
    // The graph context retains the route's artifact label. Its erasure
    // preserves the old same-configuration comparison in full.
    assert_ne!(
        selected_unit["functions"][0]["hypothesis_context"]["artifact"],
        profile_unit["functions"][0]["hypothesis_context"]["artifact"]
    );
    qcore_audit::contract_dependencies::erase_hypotheses(&mut selected_unit);
    qcore_audit::contract_dependencies::erase_hypotheses(&mut profile_unit);
    assert_eq!(selected_unit, profile_unit);
}

/// The selection is one setting like any other: the command line and the
/// configuration must agree, and a malformed selection or one naming a library
/// the profile does not declare refuses before any report.
#[test]
fn a_selection_is_declared_once_and_refuses_when_malformed() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let one = fixture.config(
        "one.json",
        &json!({"schema_version": 1, "name": "one", "groups": [
            {"library": "sample", "files": ["src/unit.c"]}]}),
    );
    let two = fixture.config(
        "two.json",
        &json!({"schema_version": 1, "name": "two", "groups": [
            {"library": "sample", "files": ["src/extra_0.c"]}]}),
    );
    // Configuration only, relative to the configuration file.
    let config = fixture.config(
        "current.json",
        &json!({"schema_version": 1, "selection": "one.json"}),
    );
    let mut args = fixture.base_args("config");
    args.extend(strings(&["--config", &config]));
    succeeded(&fixture.run(&args));
    assert_eq!(
        fixture.read("config/report.json")["units"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Both forms, the same file: accepted; different files: refused.
    let mut args = fixture.base_args("both");
    args.extend(strings(&["--selection", &one, "--config", &config]));
    succeeded(&fixture.run(&args));
    let mut args = fixture.base_args("conflict");
    args.extend(strings(&["--selection", &two, "--config", &config]));
    refused(&fixture.run(&args), "`selection` conflicts");
    // A library the profile does not declare.
    let foreign = fixture.config(
        "foreign.json",
        &json!({"schema_version": 1, "name": "foreign", "groups": [
            {"library": "elsewhere", "files": ["src/unit.c"]}]}),
    );
    let mut args = fixture.base_args("foreign");
    args.extend(strings(&["--selection", &foreign]));
    refused(&fixture.run(&args), "does not declare");
    assert!(!fixture.0.join("foreign").exists());
    // A path outside the checkout.
    let escape = fixture.config(
        "escape.json",
        &json!({"schema_version": 1, "name": "escape", "groups": [
            {"library": "sample", "files": ["../outside.c"]}]}),
    );
    let mut args = fixture.base_args("escape");
    args.extend(strings(&["--selection", &escape]));
    refused(&fixture.run(&args), "plain relative path");
    assert!(!fixture.0.join("escape").exists());
}

fn read_load_path_crate_names(path: &Path) -> std::collections::BTreeSet<String> {
    let doc: serde_json::Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let mut names = std::collections::BTreeSet::new();
    if let Some(crates) = doc.get("crates").and_then(|v| v.as_array()) {
        for record in crates {
            names.insert(record["name"].as_str().unwrap().to_owned());
        }
    }
    if let Some(includes) = doc.get("includes").and_then(|v| v.as_array()) {
        let base_dir = path.parent().unwrap();
        for inc in includes {
            let inc_path = base_dir.join(inc.as_str().unwrap());
            let settings: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&inc_path).unwrap()).unwrap();
            names.insert(settings["crate"]["name"].as_str().unwrap().to_owned());
        }
    }
    names
}

fn partition_shipped_and_user_scopes(
    libraries: &std::collections::BTreeMap<String, qcore_audit::providers::LibraryProviderScope>,
    shipped_crates: &std::collections::BTreeSet<String>,
    user_crates: &std::collections::BTreeSet<String>,
) -> Result<
    (
        std::collections::BTreeMap<String, qcore_audit::providers::LibraryProviderScope>,
        Vec<String>,
    ),
    String,
> {
    let mut shipped_names = std::collections::BTreeSet::new();
    let mut user_only_scopes = Vec::new();
    for (lib, scope) in libraries {
        let mut uses_user = false;
        for entry in &scope.providers {
            let crate_name = entry.split(':').next().unwrap_or(entry);
            if shipped_crates.contains(crate_name) {
                continue;
            }
            if user_crates.contains(crate_name) {
                uses_user = true;
            } else {
                return Err(format!(
                    "library `{lib}` references unknown provider crate `{crate_name}` \
                     present in neither contract-load-path.json nor user-crates-load-path.json"
                ));
            }
        }
        if uses_user {
            user_only_scopes.push(lib.clone());
        } else {
            shipped_names.insert(lib.clone());
        }
    }
    let mut shipped_scopes = std::collections::BTreeMap::new();
    for lib in &shipped_names {
        let mut scope = libraries[lib].clone();
        for dep in &scope.dependent_libraries {
            if !libraries.contains_key(dep) {
                return Err(format!(
                    "library `{lib}` lists undeclared dependent library `{dep}`"
                ));
            }
        }
        scope
            .dependent_libraries
            .retain(|dep| shipped_names.contains(dep));
        shipped_scopes.insert(lib.clone(), scope);
    }
    Ok((shipped_scopes, user_only_scopes))
}

fn expected_transitive_closure(
    scopes: &std::collections::BTreeMap<String, qcore_audit::providers::LibraryProviderScope>,
    root: &str,
) -> Vec<String> {
    let mut visited = std::collections::BTreeSet::new();
    let mut order = Vec::new();
    fn visit(
        scopes: &std::collections::BTreeMap<String, qcore_audit::providers::LibraryProviderScope>,
        current: &str,
        visited: &mut std::collections::BTreeSet<String>,
        order: &mut Vec<String>,
    ) {
        if !visited.insert(current.to_owned()) {
            return;
        }
        order.push(current.to_owned());
        if let Some(scope) = scopes.get(current) {
            for dep in &scope.dependent_libraries {
                visit(scopes, dep, visited, order);
            }
        }
    }
    visit(scopes, root, &mut visited, &mut order);
    order
}

#[test]
fn library_providers_resolve_dependent_library_closure_and_refuse_cycles_or_missing_libraries() {
    use qcore_audit::providers::{
        LibraryProviderScope, LibraryProvidersFile, SelectionSource, resolve_library_providers,
        resolve_library_providers_table,
    };
    use std::collections::BTreeMap;

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fb_file = LibraryProvidersFile::load(
        &repo_root.join("contract/profiles/fluent-bit/library-providers.json"),
    )
    .expect("fluent-bit library-providers.json must parse");
    let load_path = repo_root.join("providers/contract-load-path.json");
    let user_load_path = repo_root.join("providers/user-crates-load-path.json");
    let shipped_crates = read_load_path_crate_names(&load_path);
    let user_crates = read_load_path_crate_names(&user_load_path);
    let (shipped_scopes, user_only_scopes) =
        partition_shipped_and_user_scopes(&fb_file.libraries, &shipped_crates, &user_crates)
            .expect("library-providers.json scopes must partition cleanly into shipped and user");
    let shipped_keys: Vec<String> = shipped_scopes.keys().cloned().collect();
    assert!(!shipped_keys.is_empty());
    assert!(!user_only_scopes.is_empty());

    let table = resolve_library_providers_table(
        &load_path,
        &shipped_scopes,
        &shipped_keys,
        false,
        SelectionSource::Configuration,
        None,
    )
    .expect("shipped fluent-bit library provider scopes must resolve");
    // (a) Every shipped scope's closure equals the transitive dependency closure
    // computed from library-providers.json restricted to shipped scopes.
    for lib in &shipped_keys {
        let slice = table.slice_for(lib).unwrap();
        assert_eq!(
            slice.library_closure,
            expected_transitive_closure(&shipped_scopes, lib),
            "closure mismatch for `{lib}`"
        );
    }
    // (b) `chunkio` loads only libc + chunkio (much smaller than `fluent_bit`).
    let chunkio_slice = table.slice_for("chunkio").unwrap();
    let fb_slice = table.slice_for("fluent_bit").unwrap();
    assert!(chunkio_slice.resolved.modules().len() < fb_slice.resolved.modules().len());

    // (c) Requesting any user-crates-load-path.json scope against
    // contract-load-path.json alone fails closed.
    for user_scope in &user_only_scopes {
        let err = resolve_library_providers(
            &load_path,
            &fb_file.libraries,
            user_scope,
            false,
            SelectionSource::Configuration,
            None,
        )
        .expect_err("user-crate scope must fail closed against contract-load-path.json alone");
        assert!(
            err.contains("not on the contract load path") || err.contains("QI014"),
            "unexpected error for user scope `{user_scope}`: {err}"
        );
    }

    // Fail-closed self-test: a scope referencing a crate absent from both
    // manifests is refused with the offending crate named.
    let mut drifted = fb_file.libraries.clone();
    drifted.insert(
        "phantom".to_owned(),
        LibraryProviderScope {
            providers: vec!["quirin-provider-nonexistent".into()],
            dependent_libraries: vec![],
        },
    );
    let err = partition_shipped_and_user_scopes(&drifted, &shipped_crates, &user_crates)
        .expect_err("unknown provider crate must fail closed");
    assert!(
        err.contains("quirin-provider-nonexistent"),
        "unexpected error: {err}"
    );

    // Cycle refusal.
    let cyclic = BTreeMap::from([
        (
            "a".to_owned(),
            LibraryProviderScope {
                providers: vec!["quirin-provider-libc".into()],
                dependent_libraries: vec!["b".into()],
            },
        ),
        (
            "b".to_owned(),
            LibraryProviderScope {
                providers: vec!["qcore-provider-chunkio".into()],
                dependent_libraries: vec!["a".into()],
            },
        ),
    ]);
    let err = resolve_library_providers(
        &load_path,
        &cyclic,
        "a",
        false,
        SelectionSource::Configuration,
        None,
    )
    .unwrap_err();
    assert!(
        err.contains("library dependency cycle"),
        "unexpected: {err}"
    );

    // Unknown dependent library refusal.
    let missing_dep = BTreeMap::from([(
        "a".to_owned(),
        LibraryProviderScope {
            providers: vec!["quirin-provider-libc".into()],
            dependent_libraries: vec!["nonexistent".into()],
        },
    )]);
    let err = resolve_library_providers(
        &load_path,
        &missing_dep,
        "a",
        false,
        SelectionSource::Configuration,
        None,
    )
    .unwrap_err();
    assert!(
        err.contains("unknown dependent library `nonexistent`"),
        "unexpected: {err}"
    );
}

#[test]
fn current_route_executes_per_library_slices_with_dependent_library_contracts() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let checkout = fixture.0.join("checkout");
    let consumer_src = "unsigned char *alloc(void);\nvoid close_handle(unsigned char *p);\n\
                        void consumer_fn(void) { unsigned char *p = alloc(); close_handle(p); }\n";
    fs::write(checkout.join("src/consumer.c"), consumer_src).unwrap();
    git(&checkout, &["add", "src/consumer.c"]);
    git(
        &checkout,
        &[
            "-c",
            "user.name=Audit Fixture",
            "-c",
            "user.email=audit@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "Add consumer unit",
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
    let profile = fixture.0.join("profiles/sample");
    let make_lib = |files: &[(&str, &str)]| {
        json!({
            "pin": "sample",
            "source_roots": [{"root": "src", "selection": "top_level"}],
            "audited_files": files.iter().map(|(path, text)| json!({
                "path": path, "sha256": sha256_hex(text.as_bytes())
            })).collect::<Vec<_>>(),
            "source_witnesses": [], "permitted_mechanisms": [], "operation_summaries": {},
            "api_dispositions": {}, "accepted_builds": [], "required_evidence": [],
            "typed_import": null, "callback_summaries": {}, "boolean_field_models": [],
            "provider": null,
        })
    };
    fs::write(
        profile.join("profile.json"),
        json!({
            "schema_version": 1,
            "source_set": "sample",
            "pins": {"sample": {"git_commit": commit, "clean_paths": [], "description": "multi-lib"}},
            "libraries": {
                "sample": make_lib(&[("src/unit.c", SOURCE)]),
                "consumer": make_lib(&[("src/consumer.c", consumer_src)]),
            },
            "resource_contract_manifest": "../../contracts.json",
            "provider_manifests": [],
        })
        .to_string(),
    )
    .unwrap();
    let mut commands: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(fixture.0.join("compile_commands.json")).unwrap())
            .unwrap();
    commands.push(json!({
        "directory": checkout,
        "file": "src/consumer.c",
        "arguments": [&clang, "-std=c11", "-c", "src/consumer.c", "-o", "src/consumer.o"],
    }));
    fs::write(
        fixture.0.join("compile_commands.json"),
        serde_json::to_string(&commands).unwrap(),
    )
    .unwrap();

    // 1. With `dependent_libraries: ["sample"]`, `consumer` receives `quirin-provider-alpha`
    // (`alloc`) in addition to its own `qcore-provider-beta` (`close_handle`), so all calls in
    // both `sample` and `consumer` match declared contracts (`Pending` on unpinned provider
    // contracts, with `contract_bound: true` on every function).
    let selection = fixture.config(
        "scoped-selection.json",
        &json!({
            "schema_version": 1,
            "name": "scoped",
            "groups": [
                {
                    "library": "sample",
                    "files": ["src/unit.c"],
                    "providers": ["quirin-provider-alpha"]
                },
                {
                    "library": "consumer",
                    "files": ["src/consumer.c"],
                    "providers": ["qcore-provider-beta"],
                    "dependent_libraries": ["sample"]
                }
            ]
        }),
    );
    let mut args = fixture.base_args("scoped");
    args.extend(strings(&[
        "--selection",
        &selection,
        "--load-path",
        "providers/contract-load-path.json",
    ]));
    succeeded(&fixture.run(&args));
    let report = fixture.read("scoped/report.json");
    let units = report["units"].as_array().unwrap();
    assert_eq!(units.len(), 2);
    assert_eq!(units[0]["library"], "sample");
    assert_eq!(units[0]["status"], "Pending");
    assert_eq!(units[0]["reason_code"], "contract-pin-mismatch");
    assert_eq!(units[1]["library"], "consumer");
    assert_eq!(units[1]["status"], "Pending");
    assert_eq!(units[1]["reason_code"], "contract-pin-mismatch");
    let sidecar = fixture.read("scoped/report.contracts.json");
    assert_eq!(
        sidecar["library_provider_selection"]["mode"],
        "per-library-slice"
    );
    let recorded_libs = sidecar["library_provider_selection"]["libraries"]
        .as_array()
        .unwrap();
    assert_eq!(recorded_libs.len(), 2);

    // 2. Without `dependent_libraries: ["sample"]`, `consumer` loads only `qcore-provider-beta:beta/other.qcore`
    // (no contract for `alloc`), so `consumer` is fail-closed (`Unknown`) while `sample` stays `Pending`.
    let isolated_selection = fixture.config(
        "isolated-selection.json",
        &json!({
            "schema_version": 1,
            "name": "isolated",
            "groups": [
                {
                    "library": "sample",
                    "files": ["src/unit.c"],
                    "providers": ["quirin-provider-alpha"]
                },
                {
                    "library": "consumer",
                    "files": ["src/consumer.c"],
                    "providers": ["qcore-provider-beta:beta/other.qcore"]
                }
            ]
        }),
    );
    let mut args = fixture.base_args("isolated");
    args.extend(strings(&[
        "--selection",
        &isolated_selection,
        "--load-path",
        "providers/contract-load-path.json",
    ]));
    succeeded(&fixture.run(&args));
    let isolated_report = fixture.read("isolated/report.json");
    let isolated_units = isolated_report["units"].as_array().unwrap();
    assert_eq!(isolated_units[0]["status"], "Pending");
    assert_eq!(isolated_units[1]["status"], "Unknown");
}

/// Card CURRENT-MONKEY-LINKED-CONFIGURATION: `--monkey-linked` analyses
/// Monkey's units as the main compile database configures them (label
/// `monkey`), excluding `mk_core/deps/` and the files outside the Monkey unit
/// rule. A standalone Monkey database is then accounted for, never analysed:
/// a unit with a linked counterpart is replaced by it and one without stays as
/// a not-linked `Unknown` unit under its own `monkey-libevent` key. The
/// setting is declared once, and a group that already takes a Monkey label or
/// unit, or a database with no Monkey unit, refuses.
#[test]
fn a_linked_monkey_run_replaces_or_keeps_every_standalone_unit() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let checkout = fixture.0.join("checkout");
    let linked_files = [
        (
            "lib/monkey/mk_core/mk_event.c",
            "int mk_event_init(void) { return 0; }\n",
        ),
        ("lib/monkey/mk_server/mk_fifo.c", SOURCE),
        (
            "lib/monkey/tls/tls_openssl.c",
            "int mk_tls_init(void) { return 1; }\n",
        ),
        (
            "lib/monkey/mk_core/deps/dep.c",
            "int dep_fn(void) { return 2; }\n",
        ),
        (
            "lib/monkey/mk_bin/monkey.c",
            "int monkey_main(void) { return 3; }\n",
        ),
    ];
    let stub = "int mk_tls_init(void) { return 0; }\n";
    for (path, text) in linked_files
        .iter()
        .copied()
        .chain([("lib/monkey/tls/tls_stub.c", stub)])
    {
        fs::create_dir_all(checkout.join(path).parent().unwrap()).unwrap();
        fs::write(checkout.join(path), text).unwrap();
    }
    git(&checkout, &["add", "lib"]);
    git(
        &checkout,
        &[
            "-c",
            "user.name=Audit Fixture",
            "-c",
            "user.email=audit@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "Monkey units",
        ],
    );
    // The main database: the fixture's units plus Monkey's, as linked.
    let mut commands: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(fixture.0.join("compile_commands.json")).unwrap())
            .unwrap();
    for (path, _) in linked_files {
        commands.push(json!({
            "directory": checkout, "file": path,
            "arguments": [&clang, "-std=c11", "-c", path, "-o", path.replace(".c", ".o")],
        }));
    }
    fs::write(
        fixture.0.join("linked.json"),
        serde_json::to_string(&commands).unwrap(),
    )
    .unwrap();
    // The standalone, forced-Libevent copy: one unit with a linked
    // counterpart and one without.
    let copy = fixture.0.join("monkey-source");
    let standalone = [
        (
            "mk_core/mk_event.c",
            "int mk_event_init(void) { return 0; }\n",
        ),
        ("tls/tls_stub.c", stub),
    ];
    for (path, text) in standalone {
        fs::create_dir_all(copy.join(path).parent().unwrap()).unwrap();
        fs::write(copy.join(path), text).unwrap();
    }
    fs::write(
        fixture.0.join("standalone.json"),
        json!(
            standalone
                .iter()
                .map(|(path, _)| json!({
                    "directory": copy, "file": path,
                    "arguments": [&clang, "-DMK_EVENT_LOOP_LIBEVENT", "-std=c11", "-c", path,
                                  "-o", path.replace(".c", ".o")],
                }))
                .collect::<Vec<_>>()
        )
        .to_string(),
    )
    .unwrap();
    let linked_args = |out: &str| {
        let mut args = fixture.base_args(out);
        args[5] = "linked.json".into();
        args
    };
    let mut args = linked_args("linked");
    args.extend(strings(&[
        "--monkey-linked",
        "--monkey-database",
        "standalone.json",
    ]));
    let output = fixture.run(&args);
    succeeded(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("monkey: Monkey as linked into fluent-bit (3 unit(s) of the compile database); 1 standalone unit(s) replaced, 1 not linked"),
        "{stdout}"
    );
    let report = fixture.read("linked/report.json");
    let keys: Vec<String> = report["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|unit| {
            format!(
                "{}/{}",
                unit["library"].as_str().unwrap(),
                unit["file"].as_str().unwrap()
            )
        })
        .filter(|key| key.contains("lib/monkey"))
        .collect();
    assert_eq!(
        keys,
        [
            "monkey/lib/monkey/mk_core/mk_event.c",
            "monkey/lib/monkey/mk_server/mk_fifo.c",
            "monkey/lib/monkey/tls/tls_openssl.c",
            "monkey-libevent/lib/monkey/tls/tls_stub.c",
        ]
    );
    let units = report["units"].as_array().unwrap();
    let stub_row = units
        .iter()
        .find(|unit| unit["file"] == "lib/monkey/tls/tls_stub.c")
        .unwrap();
    assert_eq!(stub_row["status"], "Unknown");
    assert_eq!(stub_row["reason_code"], "environment-unavailable");
    assert!(
        stub_row["reason"]
            .as_str()
            .unwrap()
            .starts_with("not linked:")
    );
    assert_eq!(stub_row["not_projected"], json!(["mk_tls_init"]));
    let fifo = units
        .iter()
        .find(|unit| unit["file"] == "lib/monkey/mk_server/mk_fifo.c")
        .unwrap();
    // Analysed like any unit: the same text as `src/unit.c`, the same verdict.
    let plain = units
        .iter()
        .find(|unit| unit["file"] == "src/unit.c")
        .unwrap();
    assert_eq!(fifo["status"], plain["status"]);
    assert_ne!(fifo["status"], "Unknown");
    let record = &fixture.read("linked/report.contracts.json")["monkey_configuration"];
    assert_eq!(record["analysed"], "linked");
    assert_eq!(
        record["units"],
        json!([
            "lib/monkey/mk_core/mk_event.c",
            "lib/monkey/mk_server/mk_fifo.c",
            "lib/monkey/tls/tls_openssl.c"
        ])
    );
    assert_eq!(
        record["replaced"],
        json!([{"standalone": "monkey-libevent/lib/monkey/mk_core/mk_event.c",
                "linked": "monkey/lib/monkey/mk_core/mk_event.c"}])
    );
    assert_eq!(
        record["not_linked"][0]["unit"],
        "monkey-libevent/lib/monkey/tls/tls_stub.c"
    );
    assert_eq!(
        fixture.read("linked/report.invocation.json")["monkey_linked"],
        true
    );

    // Without a standalone database: only the linked units, nothing accounted.
    let mut args = linked_args("only-linked");
    args.push("--monkey-linked".into());
    succeeded(&fixture.run(&args));
    let only = fixture.read("only-linked/report.json");
    assert!(
        only["units"]
            .as_array()
            .unwrap()
            .iter()
            .all(|unit| unit["library"] != "monkey-libevent")
    );
    let record = &fixture.read("only-linked/report.contracts.json")["monkey_configuration"];
    assert_eq!(record["replaced"], json!([]));
    assert_eq!(record["not_linked"], json!([]));

    // The standalone route is unchanged: its units are analysed under
    // `monkey-libevent`, and nothing records a Monkey configuration.
    let mut args = linked_args("standalone");
    args.extend(strings(&["--monkey-database", "standalone.json"]));
    succeeded(&fixture.run(&args));
    let old = fixture.read("standalone/report.json");
    assert!(
        old["units"]
            .as_array()
            .unwrap()
            .iter()
            .all(|unit| unit["library"] != "monkey")
    );
    assert!(
        old["units"]
            .as_array()
            .unwrap()
            .iter()
            .any(|unit| unit["library"] == "monkey-libevent")
    );
    assert!(fixture.read("standalone/report.contracts.json")["monkey_configuration"].is_null());
    assert!(fixture.read("standalone/report.invocation.json")["monkey_linked"].is_null());

    // Refusals.
    let mut args = fixture.base_args("no-monkey");
    args.push("--monkey-linked".into());
    refused(&fixture.run(&args), "contains no Monkey sources");
    let mut args = linked_args("twice");
    args.extend(strings(&["--monkey-linked", "--monkey-linked"]));
    refused(&fixture.run(&args), "--monkey-linked is given twice");
    let config = fixture.config(
        "unlinked.json",
        &json!({"schema_version": 1, "monkey_linked": false}),
    );
    let mut args = linked_args("conflict");
    args.extend(strings(&["--monkey-linked", "--config", &config]));
    refused(&fixture.run(&args), "monkey_linked");
    let labelled = fixture.config(
        "labelled.json",
        &json!({"schema_version": 1, "name": "labelled", "groups": [
            {"library": "sample", "label": "monkey", "files": ["src/unit.c"]}]}),
    );
    let mut args = linked_args("labelled");
    args.extend(strings(&["--monkey-linked", "--selection", &labelled]));
    refused(&fixture.run(&args), "already uses the label");
    let twice = fixture.config(
        "twice-selected.json",
        &json!({"schema_version": 1, "name": "twice", "groups": [
            {"library": "sample", "files": ["lib/monkey/mk_server/mk_fifo.c"]}]}),
    );
    let mut args = linked_args("twice-selected");
    args.extend(strings(&["--monkey-linked", "--selection", &twice]));
    refused(&fixture.run(&args), "already selects the Monkey unit");
}

/// Card PROVIDER-REGISTRY-OPT-IN: `current` takes a bounds provider by crate
/// name from Cargo's registry cache, on the command line and in the
/// configuration, reports where it came from, and refuses a missing one.
#[test]
fn a_bounds_provider_is_named_by_crate_or_refused() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, true);
    let cargo_home = fixture.0.join("cargo");
    let provider = cargo_home.join("registry/src/index/quirin-bounds-provider-cached-1.2.3");
    fs::create_dir_all(&provider).unwrap();
    fs::write(
        provider.join("bounds.qv"),
        "module contract;\nextern fn cached_len(n: usize) -> usize\ncontract {\n    requires array_bounds_contract_v1;\n    quant #bounds ret_le #n;\n};\n",
    )
    .unwrap();
    let config = fixture.config(
        "bounds.json",
        &json!({"schema_version": 1, "bounds_providers": ["cached"]}),
    );
    let run = |out: &str, extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&fixture.0)
            .env("CARGO_HOME", &cargo_home)
            .env_remove("QUIRIN_BOUNDS_PROVIDERS")
            .arg("current")
            .args(fixture.base_args(out))
            .args(extra)
            .output()
            .unwrap()
    };
    let loaded = "quirin-bounds-provider-cached-1.2.3` (version: 1.2.3, origin: registry)";
    for (out, extra) in [
        ("named", ["--bounds-provider", "cached"]),
        ("configured", ["--config", config.as_str()]),
    ] {
        let output = run(out, &extra);
        succeeded(&output);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains(loaded), "{stdout}");
    }
    let unnamed = run("unnamed", &["--array-bounds"]);
    succeeded(&unnamed);
    let stdout = String::from_utf8_lossy(&unnamed.stdout);
    assert!(!stdout.contains("provider-cached"), "{stdout}");
    refused(
        &run("absent", &["--bounds-provider", "absent"]),
        "`absent` is not a directory",
    );

    // Card PROVIDER-LOCAL-ROOT-IN-AUDITED-PROJECT: the directory this run
    // starts in holds the checkout, so its `providers/` needs naming.
    let own = "providers/quirin-bounds-provider-own";
    fs::create_dir_all(fixture.0.join(own)).unwrap();
    fs::copy(
        provider.join("bounds.qv"),
        fixture.0.join(own).join("bounds.qv"),
    )
    .unwrap();
    let ignored = run("ignored", &["--array-bounds"]);
    succeeded(&ignored);
    let stdout = String::from_utf8_lossy(&ignored.stdout);
    assert!(stdout.contains("array-bounds: ignored `"), "{stdout}");
    assert!(!stdout.contains("provider-own"), "{stdout}");
    let named = run("own", &["--bounds-provider", own]);
    succeeded(&named);
    let stdout = String::from_utf8_lossy(&named.stdout);
    assert!(stdout.contains("origin: named"), "{stdout}");
    assert!(!stdout.contains("ignored"), "{stdout}");
}

/// Card MEMBER-FOLD-UNLINKED-UNIT-NO-FACTS: under `--monkey-linked`, a
/// standalone Monkey unit not compiled into the linked binary (`tls_stub.c`)
/// stays `Unknown` in the report denominator as `not linked:`, yet does not
/// open constructor-stated members (rule 14e) or count as an analysed unit
/// without facts; an analysed unit that fails to compile still opens every
/// stated member fail-closed.
#[test]
fn a_linked_monkey_unlinked_unit_does_not_open_constructor_stated_members() {
    let Some(clang) = clang() else { return };
    let fixture = Fixture::new(&clang, false);
    let checkout = fixture.0.join("checkout");

    // Constructor contract stating `op.op_cb |-> #absent` and a consumer
    // invoking `op.op_cb`.
    let op_contract = "module contract;\n\
extern fn op_new() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_return_owned(nonnull);\n\
    quant live #result: op.op_cb |-> #absent;\n\
};\n\
extern fn op_destroy(o: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_released(o, nonnull);\n\
    ensures normal resource_callback_member_invoked(o, op.op_cb, _, o);\n\
    ensures normal resource_return_none();\n\
};\n";
    fs::write(fixture.0.join("op.qcore"), op_contract).unwrap();
    fs::write(
        fixture.0.join("op-contracts.json"),
        json!({"schema_version": 1, "modules": ["heap.qcore", "op.qcore"]}).to_string(),
    )
    .unwrap();

    // Update `src/unit.c` so a linked unit reads `op.op_cb` via `op_destroy`,
    // and add Monkey units (one linked, one standalone-only `tls_stub.c`).
    let op_unit = "struct op { void (*op_cb)(struct op *); };\n\
struct op *op_new(void);\n\
void op_destroy(struct op *o);\n\
void subject(void) { struct op *o = op_new(); op_destroy(o); }\n";
    fs::write(checkout.join("src/unit.c"), op_unit).unwrap();
    let linked_monkey = "lib/monkey/mk_core/mk_event.c";
    let unlinked_stub = "lib/monkey/tls/tls_stub.c";
    for (path, text) in [
        (linked_monkey, "int mk_event_init(void) { return 0; }\n"),
        (unlinked_stub, "int mk_tls_init(void) { return 0; }\n"),
    ] {
        fs::create_dir_all(checkout.join(path).parent().unwrap()).unwrap();
        fs::write(checkout.join(path), text).unwrap();
    }
    git(&checkout, &["add", "src/unit.c", "lib"]);
    git(
        &checkout,
        &[
            "-c",
            "user.name=Audit Fixture",
            "-c",
            "user.email=audit@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "Op reader and Monkey units",
        ],
    );

    // Helper to keep `profile.json` pinned to the checkout's current HEAD so
    // the fixture contracts remain in force (producing `Safe` rather than
    // `contract-pin-mismatch`).
    let sync_profile_pin = |checkout: &Path| {
        let head = String::from_utf8(
            Command::new("git")
                .current_dir(checkout)
                .args(["rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_owned();
        let profile_path = fixture.0.join("profiles/sample/profile.json");
        let mut profile: Value =
            serde_json::from_str(&fs::read_to_string(&profile_path).unwrap()).unwrap();
        profile["pins"]["sample"]["git_commit"] = json!(head);
        for entry in profile["libraries"]["sample"]["audited_files"]
            .as_array_mut()
            .unwrap()
        {
            if entry["path"] == "src/unit.c" {
                entry["sha256"] = json!(sha256_hex(op_unit.as_bytes()));
            }
        }
        fs::write(&profile_path, profile.to_string()).unwrap();
    };
    sync_profile_pin(&checkout);

    // Main compile database: fixture units + linked Monkey unit (no tls_stub.c).
    let mut commands: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(fixture.0.join("compile_commands.json")).unwrap())
            .unwrap();
    commands.push(json!({
        "directory": checkout,
        "file": linked_monkey,
        "arguments": [&clang, "-std=c11", "-c", linked_monkey, "-o", "mk_event.o"],
    }));
    fs::write(
        fixture.0.join("linked.json"),
        serde_json::to_string(&commands).unwrap(),
    )
    .unwrap();

    // Standalone Monkey database: includes `tls_stub.c` which is not linked.
    let copy = fixture.0.join("monkey-source");
    for (path, text) in [
        (
            "mk_core/mk_event.c",
            "int mk_event_init(void) { return 0; }\n",
        ),
        ("tls/tls_stub.c", "int mk_tls_init(void) { return 0; }\n"),
    ] {
        fs::create_dir_all(copy.join(path).parent().unwrap()).unwrap();
        fs::write(copy.join(path), text).unwrap();
    }
    fs::write(
        fixture.0.join("standalone.json"),
        json!([
            {
                "directory": copy,
                "file": "mk_core/mk_event.c",
                "arguments": [&clang, "-DMK_EVENT_LOOP_LIBEVENT", "-std=c11", "-c", "mk_core/mk_event.c", "-o", "mk_event.o"],
            },
            {
                "directory": copy,
                "file": "tls/tls_stub.c",
                "arguments": [&clang, "-DMK_EVENT_LOOP_LIBEVENT", "-std=c11", "-c", "tls/tls_stub.c", "-o", "tls_stub.o"],
            },
        ])
        .to_string(),
    )
    .unwrap();

    // 1. Run with `--monkey-linked`: `tls_stub.c` is accounted for as `not linked:`,
    //    yet `op.op_cb` stays kept and `subject` stays Safe.
    let mut args = fixture.base_args("linked-ok");
    args[5] = "linked.json".into();
    args.extend(strings(&[
        "--contract-manifest",
        "op-contracts.json",
        "--monkey-linked",
        "--monkey-database",
        "standalone.json",
    ]));
    succeeded(&fixture.run(&args));

    let report = fixture.read("linked-ok/report.json");
    let stub_row = report["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["file"] == unlinked_stub)
        .unwrap();
    assert_eq!(stub_row["status"], "Unknown");
    assert!(
        stub_row["reason"]
            .as_str()
            .unwrap()
            .starts_with("not linked:")
    );
    let subject_row = report["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["file"] == "src/unit.c")
        .unwrap();
    assert_eq!(
        subject_row["functions"][0]["status"], "Safe",
        "{subject_row}"
    );
    assert_eq!(
        subject_row["functions"][0]["contract_dependencies"]["stated_members"],
        json!(["op.op_cb"]),
        "{subject_row}"
    );

    let cb = &fixture.read("linked-ok/report.contracts.json")["callback_members"];
    assert_eq!(cb["units_without_facts"], 0, "{cb}");
    assert_eq!(cb["units_without_facts_named"], json!([]), "{cb}");
    assert_eq!(
        cb["units_not_linked_named"],
        json!(["monkey-libevent/lib/monkey/tls/tls_stub.c"]),
        "{cb}"
    );
    assert_eq!(
        cb["constructed_states"]["members"]["op.op_cb"]["kept"], true,
        "{cb}"
    );
    assert_eq!(cb["constructed_states"]["demoted"], json!([]), "{cb}");

    // 2. Fail-closed check: add a selected unit with no compile record
    //    (`src/absent.c`), which is NOT explicitly unlinked. It must open
    //    `op.op_cb` and demote `subject` to Unknown.
    fs::write(
        checkout.join("src/absent.c"),
        "int absent_fn(void) { return 0; }\n",
    )
    .unwrap();
    git(&checkout, &["add", "src/absent.c"]);
    git(
        &checkout,
        &[
            "-c",
            "user.name=Audit Fixture",
            "-c",
            "user.email=audit@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "Add absent unit",
        ],
    );
    sync_profile_pin(&checkout);
    let selection = fixture.config(
        "with-absent.json",
        &json!({
            "schema_version": 1,
            "name": "with-absent",
            "groups": [{"library": "sample", "files": ["src/unit.c", "src/absent.c"]}],
        }),
    );
    let mut args = fixture.base_args("linked-absent");
    args[5] = "linked.json".into();
    args.extend(strings(&[
        "--contract-manifest",
        "op-contracts.json",
        "--selection",
        &selection,
        "--monkey-linked",
        "--monkey-database",
        "standalone.json",
    ]));
    succeeded(&fixture.run(&args));

    let report_absent = fixture.read("linked-absent/report.json");
    let subject_absent = report_absent["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["file"] == "src/unit.c")
        .unwrap();
    assert_eq!(
        subject_absent["functions"][0]["status"], "Unknown",
        "{subject_absent}"
    );
    let cb_absent = &fixture.read("linked-absent/report.contracts.json")["callback_members"];
    assert_eq!(cb_absent["units_without_facts"], 1, "{cb_absent}");
    assert_eq!(
        cb_absent["units_without_facts_named"],
        json!(["sample/src/absent.c"]),
        "{cb_absent}"
    );
    assert_eq!(
        cb_absent["constructed_states"]["members"]["op.op_cb"]["kept"], false,
        "{cb_absent}"
    );
}
