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

//! Card PROVIDER-LOCAL-ROOT-IN-AUDITED-PROJECT: an audited project does not
//! supply its own trusted contracts unless the user names them. Every run is a
//! child process with its own working directory, `CARGO_HOME` and variables.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// `project/src/unit.c` has one access that only a contract of `own_len`
/// bounds; the tool's own providers do not declare that function.
struct Fixture(PathBuf);

impl Fixture {
    fn new(tag: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("qcore-local-root-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("project").join("src")).unwrap();
        fs::create_dir_all(root.join("cargo")).unwrap();
        fs::write(
            root.join("project").join("src").join("unit.c"),
            "void f(void) {\n    char buf[32];\n    unsigned int n = own_len(31);\n    buf[n] = 0;\n}\n",
        )
        .unwrap();
        Self(root)
    }

    fn path(&self, relative: &str) -> PathBuf {
        relative
            .split('/')
            .fold(self.0.clone(), |path, part| path.join(part))
    }

    /// Mark `relative` as the top of a git checkout.
    fn checkout(&self, relative: &str) {
        fs::create_dir_all(self.path(relative).join(".git")).unwrap();
    }

    fn provider(&self, relative: &str) {
        let contracts = self.path(relative).join("contracts");
        fs::create_dir_all(&contracts).unwrap();
        fs::write(
            contracts.join("bounds.qv"),
            "module contract;\nextern fn own_len(n: usize) -> usize\ncontract {\n    requires array_bounds_contract_v1;\n    quant #bounds ret_le #n;\n};\n",
        )
        .unwrap();
    }

    fn run(&self, directory: &Path, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(directory)
            .env("CARGO_HOME", self.0.join("cargo"))
            .env_remove("QUIRIN_BOUNDS_PROVIDERS")
            .env_remove("QUIRIN_PARALLEL_PROVIDERS")
            .args(arguments)
            .output()
            .unwrap()
    }

    /// `array-bounds` over the project's sources, run in `directory`.
    fn bounds(&self, directory: &str, named: &[&str]) -> String {
        let source = self.path("project/src");
        let mut arguments = vec!["array-bounds", "--source-dir", source.to_str().unwrap()];
        for name in named {
            arguments.extend(["--bounds-provider", *name]);
        }
        stdout(&self.run(&self.path(directory), &arguments))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

#[track_caller]
fn assert_ignored(output: &str) {
    assert!(output.contains("array-bounds: ignored `"), "{output}");
    assert!(output.contains("--bounds-provider"), "{output}");
    assert!(output.contains("verdict=Unknown"), "{output}");
    assert!(!output.contains("provider-own` (version"), "{output}");
}

#[track_caller]
fn assert_used(output: &str, origin: &str) {
    assert!(!output.contains("ignored"), "{output}");
    assert!(output.contains(&format!("origin: {origin})")), "{output}");
    assert!(output.contains("verdict=Safe"), "{output}");
}

#[test]
fn a_project_does_not_supply_its_own_contracts_unless_named() {
    let fixture = Fixture::new("own");
    fixture.provider("project/providers/quirin-bounds-provider-own");
    // Without a `.git` the extent of the project is unknown; with one, known.
    assert_ignored(&fixture.bounds("project", &[]));
    fixture.checkout("project");
    assert_ignored(&fixture.bounds("project", &[]));

    assert_used(&fixture.bounds("project", &["own"]), "local");
    for directory in [
        "providers/quirin-bounds-provider-own",
        "src/../providers/quirin-bounds-provider-own",
    ] {
        assert_used(&fixture.bounds("project", &[directory]), "named");
    }
}

#[test]
fn a_nested_directory_of_the_project_is_part_of_it() {
    let fixture = Fixture::new("nested");
    fixture.checkout("project");
    fixture.provider("project/tools/providers/quirin-bounds-provider-own");
    assert_ignored(&fixture.bounds("project/tools", &[]));

    // A submodule marks its top with a `.git` file and stays in the project.
    fs::write(
        fixture.path("project/src/.git"),
        "gitdir: ../.git/modules/src\n",
    )
    .unwrap();
    assert_ignored(&fixture.bounds("project/tools", &[]));
}

#[test]
fn a_directory_outside_the_project_is_used_as_before() {
    let fixture = Fixture::new("outside");
    fixture.provider("workspace/providers/quirin-bounds-provider-own");
    fixture.checkout("project");
    assert_used(&fixture.bounds("workspace", &[]), "local");
    // The same workspace is ignored when the project's extent is unknown.
    fs::remove_dir(fixture.path("project/.git")).unwrap();
    assert_ignored(&fixture.bounds("workspace", &[]));
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_into_the_project_does_not_hide_it() {
    let fixture = Fixture::new("link");
    fixture.checkout("project");
    fixture.provider("project/providers/quirin-bounds-provider-own");
    fs::create_dir_all(fixture.path("whole")).unwrap();
    fs::create_dir_all(fixture.path("single/providers")).unwrap();
    let link = |target: &str, at: &str| {
        std::os::unix::fs::symlink(fixture.path(target), fixture.path(at)).unwrap();
    };
    link("project/providers", "whole/providers");
    link(
        "project/providers/quirin-bounds-provider-own",
        "single/providers/quirin-bounds-provider-own",
    );
    link("project", "alias");
    for directory in ["whole", "single", "alias"] {
        assert_ignored(&fixture.bounds(directory, &[]));
    }

    // A link the project ships to a directory outside it is the project's.
    fixture.provider("elsewhere/quirin-bounds-provider-own");
    fs::rename(
        fixture.path("project/providers"),
        fixture.path("project/unused"),
    )
    .unwrap();
    link("elsewhere", "project/providers");
    assert_ignored(&fixture.bounds("project", &[]));
}

#[test]
fn the_tools_own_checkout_is_used_even_for_sources_inside_it() {
    let fixture = Fixture::new("tool");
    let database = fixture.path("compile_commands.json");
    let source = repository().join("compiler/tests/fixtures/ct/CT41/plain.c");
    assert!(source.is_file());
    fs::write(
        &database,
        serde_json::json!([{
            "directory": repository().canonicalize().unwrap(),
            "file": source.canonicalize().unwrap(),
            "arguments": ["clang", "-c", source.canonicalize().unwrap()],
        }])
        .to_string(),
    )
    .unwrap();
    for arguments in [
        [
            "array-bounds",
            "--compile-database",
            database.to_str().unwrap(),
        ],
        [
            "array-bounds",
            "--source-dir",
            fixture.path("project/src").to_str().unwrap(),
        ],
    ] {
        let output = stdout(&fixture.run(&repository(), &arguments));
        assert!(!output.contains("ignored"), "{output}");
        assert!(output.contains("quirin-bounds-provider-libc"), "{output}");
        assert!(
            output.contains("quirin-bounds-provider-fluent-bit"),
            "{output}"
        );
        assert!(output.contains("origin: local"), "{output}");
    }
}

#[test]
fn a_name_that_is_also_a_directory_is_refused() {
    let fixture = Fixture::new("both");
    fixture.checkout("project");
    fixture.provider("project/libc");
    fixture.provider("project/own");
    let source = fixture.path("project/src");
    let run = |pass: &str, option: &str, name: &str| {
        fixture.run(
            &fixture.path("project"),
            &[pass, "--source-dir", source.to_str().unwrap(), option, name],
        )
    };
    for (pass, option) in [
        ("array-bounds", "--bounds-provider"),
        ("parallel-races", "--parallel-provider"),
    ] {
        let output = run(pass, option, "libc");
        assert!(!output.status.success());
        assert_eq!(stdout(&output), "");
        let error = stderr(&output);
        assert!(error.contains("`./libc`"), "{error}");
        assert!(error.contains("-provider-libc`"), "{error}");
    }
    // Both spellings work, and a name of no crate is still the directory.
    assert_used(&fixture.bounds("project", &["./libc"]), "named");
    assert_used(&fixture.bounds("project", &["own"]), "named");
}

#[test]
fn a_project_crate_that_shadows_another_is_refused_by_name() {
    let fixture = Fixture::new("shadow");
    fixture.checkout("project");
    fixture.provider("project/providers/quirin-bounds-provider-libc");
    let output = fixture.run(
        &fixture.path("project"),
        &[
            "array-bounds",
            "--source-dir",
            "src",
            "--bounds-provider",
            "libc",
        ],
    );
    assert!(!output.status.success());
    let error = stderr(&output);
    assert!(error.contains("audited project"), "{error}");
}

#[test]
fn a_pipeline_records_what_it_ignored_and_refuses_a_shadowed_name() {
    let fixture = Fixture::new("pipeline");
    fixture.checkout("project");
    fixture.provider("project/providers/quirin-bounds-provider-own");
    let manifest = fixture.path("project/pipeline.toml");
    let run = |stages: &str| {
        fs::write(
            &manifest,
            format!(
                "schema = \"quirin-audit-pipeline-v1\"\nsource_dirs = [\"src\"]\noutput = \"report.json\"\n{stages}"
            ),
        )
        .unwrap();
        fixture.run(
            &fixture.path("project"),
            &["prepare", "--pipeline", "pipeline.toml"],
        )
    };
    let stage = || -> Value {
        let report: Value =
            serde_json::from_slice(&fs::read(fixture.path("project/report.json")).unwrap())
                .unwrap();
        report["stages"][0].clone()
    };
    run("[stages.array_bounds]\n");
    let ignored = stage();
    assert_eq!(ignored["verdict"], "Unknown");
    let rows = ignored["metrics"]["ignored_providers"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0]["path"].as_str().unwrap().ends_with("providers"));

    run("[stages.array_bounds]\nproviders = [\"own\"]\n");
    assert_eq!(stage()["verdict"], "Safe");
    assert!(stage()["metrics"].get("ignored_providers").is_none());

    // `libc` is the built-in provider and, here, a directory of the project.
    fixture.provider("project/libc");
    for stages in [
        "[stages.parallel_races]\nproviders = [\"libc\"]\n",
        "[stages.array_bounds]\nproviders = [\"libc\"]\n",
    ] {
        let output = run(stages);
        assert!(!output.status.success());
        assert!(
            stderr(&output).contains("libc` is both"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn the_default_load_path_of_the_audited_project_is_refused() {
    let fixture = Fixture::new("load-path");
    fixture.checkout("project");
    fs::create_dir_all(fixture.path("project/providers")).unwrap();
    fs::write(
        fixture.path("project/providers/contract-load-path.json"),
        "{\"schema_version\": 1, \"crates\": []}\n",
    )
    .unwrap();
    let project = fixture.path("project");
    let refused = fixture.run(&project, &["contracts", "src/unit.c"]);
    assert!(!refused.status.success());
    let error = stderr(&refused);
    assert!(error.contains("rejected (Unknown)"), "{error}");
    assert!(error.contains("audited project"), "{error}");
    assert!(error.contains("--load-path"), "{error}");

    let named = fixture.run(
        &project,
        &[
            "contracts",
            "src/unit.c",
            "--load-path",
            "providers/contract-load-path.json",
        ],
    );
    assert!(
        !stderr(&named).contains("audited project"),
        "{}",
        stderr(&named)
    );
}
