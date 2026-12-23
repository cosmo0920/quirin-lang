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

//! Card PROVIDER-REGISTRY-OPT-IN: a contract crate in Cargo's registry cache
//! is used only when the user names it. Every run is a child process with its
//! own `CARGO_HOME`, working directory and provider variables.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// A working directory with one source file whose access is bounded only by
/// the contract of `cached_len`, which only a crate in the cache states.
struct Fixture(PathBuf);

impl Fixture {
    fn new(tag: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("qcore-named-provider-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("src").join("unit.c"),
            "void f(void) {\n    char buf[32];\n    unsigned int n = cached_len(31);\n    buf[n] = 0;\n}\n",
        )
        .unwrap();
        let provider = root
            .join("cargo")
            .join("registry")
            .join("src")
            .join("index.crates.io-test")
            .join("quirin-bounds-provider-cached-1.2.3");
        write_provider(&provider);
        Self(root)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_quirin-audit"));
        command
            .current_dir(&self.0)
            .env("CARGO_HOME", self.0.join("cargo"))
            .env_remove("QUIRIN_BOUNDS_PROVIDERS")
            .env_remove("QUIRIN_PARALLEL_PROVIDERS");
        command
    }

    fn array_bounds(&self, named: &[&str]) -> Output {
        let mut command = self.command();
        command.args(["array-bounds", "--source-dir", "src"]);
        for name in named {
            command.args(["--bounds-provider", name]);
        }
        command.output().unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_provider(directory: &Path) {
    fs::create_dir_all(directory.join("contracts")).unwrap();
    fs::write(
        directory.join("contracts").join("bounds.qv"),
        "module contract;\nextern fn cached_len(n: usize) -> usize\ncontract {\n    requires array_bounds_contract_v1;\n    quant #bounds ret_le #n;\n};\n",
    )
    .unwrap();
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn a_cached_bounds_provider_is_used_only_when_named() {
    let fixture = Fixture::new("cached");

    // Not named: this checkout's own local providers load, the cached crate
    // does not, and the access that needs it is Unknown.
    let unnamed = stdout(&fixture.array_bounds(&[]));
    assert!(unnamed.contains("origin: local"), "{unnamed}");
    assert!(!unnamed.contains("provider-cached"), "{unnamed}");
    assert!(unnamed.contains("verdict=Unknown"), "{unnamed}");

    let named = stdout(&fixture.array_bounds(&["cached"]));
    assert!(
        named.contains("quirin-bounds-provider-cached-1.2.3` (version: 1.2.3, origin: registry)"),
        "{named}"
    );
    assert!(named.contains("verdict=Safe"), "{named}");

    let by_environment = fixture
        .command()
        .args(["array-bounds", "--source-dir", "src"])
        .env("QUIRIN_BOUNDS_PROVIDERS", "cached")
        .output()
        .unwrap();
    assert_eq!(stdout(&by_environment), named);
}

#[test]
fn a_named_provider_that_is_missing_is_an_error() {
    let fixture = Fixture::new("missing");
    let by_environment = fixture
        .command()
        .args(["array-bounds", "--source-dir", "src"])
        .env("QUIRIN_BOUNDS_PROVIDERS", fixture.0.join("absent"))
        .output()
        .unwrap();
    for output in [fixture.array_bounds(&["absent"]), by_environment] {
        assert!(!output.status.success());
        assert_eq!(stdout(&output), "");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("absent` is not a directory"), "{stderr}");
    }
}

#[test]
fn a_pipeline_reports_the_providers_of_each_stage() {
    let fixture = Fixture::new("pipeline");
    write_provider(&fixture.0.join("own"));
    fs::write(
        fixture.0.join("pipeline.toml"),
        "schema = \"quirin-audit-pipeline-v1\"\nsource_dirs = [\"src\"]\noutput = \"report.json\"\n[stages.parallel_races]\nproviders = [\"libc\"]\n[stages.array_bounds]\nproviders = [\"cached\", \"own\"]\n",
    )
    .unwrap();
    let output = fixture
        .command()
        .args(["prepare", "--pipeline", "pipeline.toml"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value =
        serde_json::from_slice(&fs::read(fixture.0.join("report.json")).unwrap()).unwrap();
    let origins = |stage: usize| -> Vec<&str> {
        report["stages"][stage]["metrics"]["providers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|provider| provider["origin"].as_str().unwrap())
            .collect()
    };
    assert_eq!(origins(0), ["built-in"]);
    assert_eq!(origins(1), ["registry", "named"]);
    assert_eq!(report["stages"][1]["verdict"], "Safe");
}
