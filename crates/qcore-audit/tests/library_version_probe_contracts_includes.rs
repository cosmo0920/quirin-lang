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

//! Card LIBRARY-VERSION-PROBE-CONTRACTS-ROUTE-INCLUDES (rule 53):
//! `quirin-audit contracts` hands its own `-I`/`-D` flags to the library
//! version probe (`ProbeDatabases::ExplicitFlags`) so a bundled `-I` directory
//! wins over system headers (`C_INCLUDE_PATH` / Clang's default search path),
//! while version mismatches, out-of-range versions, and missing headers still
//! fail closed (`Pending` / `Unknown`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

static NEXT: AtomicUsize = AtomicUsize::new(0);

const VARIABLE: &str = "QCORE_LIBRARY_VERSION_COMPILE_DATABASE";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn clang_available() -> bool {
    if qcore_c_gateway::clang_command().is_ok() {
        return true;
    }
    assert!(
        std::env::var_os("QCORE_CLANG").is_none(),
        "explicit QCORE_CLANG is invalid"
    );
    eprintln!("skipping Clang-dependent contracts-route library version probe test");
    false
}

fn driver() -> String {
    qcore_c_gateway::clang_command()
        .unwrap()
        .get_program()
        .to_string_lossy()
        .into_owned()
}

const SOURCE: &str =
    "void fakelib_reset(void);\n\nvoid use_reset(void) {\n    fakelib_reset();\n}\n";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-library-version-contracts-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        let fixture = Self(root.clone());

        // Audited C source tree.
        let checkout = root.join("checkout");
        fs::create_dir_all(checkout.join("src")).unwrap();
        fs::write(checkout.join("src/reset_user.c"), SOURCE).unwrap();

        // System headers (2.3.1), bundled headers (2.5.0), mismatched bundled
        // headers (3.0.0), out-of-range bundled headers (1.0.0), empty include
        // directory (missing header), and a -D-conditional header.
        fixture.header("system", 2, 3, 1);
        fixture.header("bundled", 2, 5, 0);
        fixture.header("other", 3, 0, 0);
        fixture.header("out_of_range", 1, 0, 0);
        fs::create_dir_all(root.join("empty_inc")).unwrap();
        let conditional = root.join("conditional/fakelib");
        fs::create_dir_all(&conditional).unwrap();
        fs::write(
            conditional.join("fakelibv.h"),
            "#define FAKELIB_VERSION_MAJOR 2\n\
             #ifdef USE_BUNDLED_MINOR\n\
             #define FAKELIB_VERSION_MINOR 5\n\
             #else\n\
             #define FAKELIB_VERSION_MINOR 9\n\
             #endif\n\
             #define FAKELIB_VERSION_PATCH 0\n",
        )
        .unwrap();

        // User provider crate with a library version range (`since "2.0"`).
        let krate = root.join("user/quirin-provider-fakelib");
        fs::create_dir_all(krate.join("src")).unwrap();
        fs::create_dir_all(krate.join("contracts/fakelib")).unwrap();
        fs::write(
            krate.join("Cargo.toml"),
            "[package]\nname = \"quirin-provider-fakelib\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        fs::write(
            krate.join("src/lib.rs"),
            "pub const NAMESPACE: &str = \"fakelib\";\npub const PUBLISHED: &[&str] = &[];\n",
        )
        .unwrap();
        fs::write(
            krate.join("library-versions.json"),
            serde_json::to_vec_pretty(&json!({
                "schema_version": 1,
                "libraries": {
                    "fakelib": {
                        "header": "fakelib/fakelibv.h",
                        "major": "FAKELIB_VERSION_MAJOR",
                        "minor": "FAKELIB_VERSION_MINOR",
                        "patch": "FAKELIB_VERSION_PATCH"
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            krate.join("contracts/fakelib/reset.qv"),
            "module contract;\n\nextern fn fakelib_reset() -> unit\ncontract {\n    \
             requires resource_contract_v1;\n    requires resource_revision(flexible);\n    \
             requires resource_library_version(fakelib, since \"2.0\");\n    \
             ensures normal resource_return_none();\n};\n",
        )
        .unwrap();
        fs::write(
            root.join("user/user-load-path.json"),
            serde_json::to_vec_pretty(&json!({
                "schema_version": 1,
                "extends": repository().join("providers/contract-load-path.json"),
                "crates": [{
                    "name": "quirin-provider-fakelib",
                    "namespace": "fakelib",
                    "version": "0.1.0",
                    "contracts": "quirin-provider-fakelib/contracts",
                    "dependencies": [],
                    "modules": ["fakelib/reset.qv"],
                    "published": {}
                }],
                "overrides": [],
                "checkers": []
            }))
            .unwrap(),
        )
        .unwrap();
        succeeded(&fixture.quirin(&[
            "plugin",
            "views",
            "--load-path",
            "user/user-load-path.json",
            "--write",
        ]));

        // Compile databases used to pin the bundled version (2.5.0) and to
        // test the QCORE_LIBRARY_VERSION_COMPILE_DATABASE override.
        fixture.database("bundled.json", &["-Ibundled"]);
        fixture.database("plain.json", &[]);
        succeeded(&fixture.quirin(&[
            "pin",
            "--load-path",
            "user/user-load-path.json",
            "--source-root",
            "checkout",
            "--compile-database",
            "bundled.json",
        ]));
        fixture
    }

    fn header(&self, directory: &str, major: u32, minor: u32, patch: u32) {
        let path = self.0.join(directory).join("fakelib");
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join("fakelibv.h"),
            format!(
                "#define FAKELIB_VERSION_MAJOR {major}\n\
                 #define FAKELIB_VERSION_MINOR {minor}\n\
                 #define FAKELIB_VERSION_PATCH {patch}\n"
            ),
        )
        .unwrap();
    }

    fn database(&self, name: &str, flags: &[&str]) {
        let file = self.0.join("checkout/src/reset_user.c");
        let mut arguments = vec![driver(), "-std=c11".to_owned()];
        arguments.extend(flags.iter().map(|flag| (*flag).to_owned()));
        arguments.extend(["-c".to_owned(), file.display().to_string()]);
        let entries = json!([{
            "directory": self.0,
            "file": file,
            "arguments": arguments,
        }]);
        fs::write(self.0.join(name), serde_json::to_vec(&entries).unwrap()).unwrap();
    }

    fn command(&self, with_system_headers: bool) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_quirin-audit"));
        command.current_dir(&self.0).env_remove(VARIABLE);
        if with_system_headers {
            command.env("C_INCLUDE_PATH", self.0.join("system"));
        } else {
            command.env_remove("C_INCLUDE_PATH");
        }
        command
    }

    fn quirin(&self, args: &[&str]) -> Output {
        self.command(true).args(args).output().unwrap()
    }

    fn json(&self, relative: &str) -> Value {
        serde_json::from_slice(&fs::read(self.0.join(relative)).unwrap()).unwrap()
    }

    fn contracts_run(
        &self,
        out: &str,
        extra_args: &[&str],
        with_system_headers: bool,
        override_database: Option<&str>,
    ) -> (String, Value) {
        let mut command = self.command(with_system_headers);
        if let Some(path) = override_database {
            command.env(VARIABLE, self.0.join(path));
        }
        let report_path = format!("{out}/report.json");
        let mut args = vec![
            "contracts",
            "--source-root",
            "checkout",
            "--load-path",
            "user/user-load-path.json",
            "--provider",
            "quirin-provider-fakelib",
            "--report",
            &report_path,
            "--jobs",
            "1",
        ];
        args.extend_from_slice(extra_args);
        succeeded(&command.args(&args).output().unwrap());
        (
            status(&self.json(&report_path)),
            self.json(&format!("{out}/report.contracts.json"))["contract_revision"]
                ["library_versions"]
                .clone(),
        )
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

fn status(report: &Value) -> String {
    report["units"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|unit| unit["functions"].as_array().unwrap())
        .find(|row| row["function"] == "use_reset")
        .unwrap_or_else(|| panic!("no use_reset row: {report}"))["status"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn declaration(record: &Value) -> &Value {
    &record["declarations"][0]
}

/// A bundled `-I` directory passed to `quirin-audit contracts` (either on the
/// CLI or via `--config`) wins over the system headers on `C_INCLUDE_PATH`,
/// while omitting `-I` falls back to Clang's default search path.
#[test]
fn contracts_route_bundled_include_wins_over_system_headers() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new();

    // 1. CLI `-I bundled`: bundled 2.5.0 wins over system 2.3.1 -> Safe.
    let (verdict, record) = fixture.contracts_run("cli-bundled", &["-I", "bundled"], true, None);
    assert_eq!(verdict, "Safe", "{record}");
    assert_eq!(declaration(&record)["in_force"], true, "{record}");
    assert_eq!(declaration(&record)["audited_version"], "2.5.0", "{record}");
    let configurations = record["configurations"].as_str().unwrap();
    assert!(
        configurations.starts_with("explicit-flags:-I "),
        "{configurations}"
    );
    let canonical_bundled = fixture.0.join("bundled").canonicalize().unwrap();
    let probed_header = record["libraries"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()["header"]
        .as_str()
        .unwrap();
    assert!(
        Path::new(probed_header)
            .canonicalize()
            .unwrap()
            .starts_with(&canonical_bundled),
        "expected bundled header under {}, got {probed_header}",
        canonical_bundled.display()
    );

    // 2. JSON `--config` with `include_dirs`: same bundled 2.5.0 -> Safe.
    fs::create_dir_all(fixture.0.join("cfg-bundled")).unwrap();
    fs::write(
        fixture.0.join("cfg-bundled/contracts.json"),
        serde_json::to_vec_pretty(&json!({
            "schema_version": 1,
            "mode": "contracts-only",
            "build": "none",
            "source_root": "../checkout",
            "include_dirs": ["../bundled"],
            "load_path": "../user/user-load-path.json",
            "providers": ["quirin-provider-fakelib"],
            "report": "report.json",
            "jobs": 1
        }))
        .unwrap(),
    )
    .unwrap();
    succeeded(&fixture.quirin(&["contracts", "--config", "cfg-bundled/contracts.json"]));
    let cfg_verdict = status(&fixture.json("cfg-bundled/report.json"));
    let cfg_record =
        fixture.json("cfg-bundled/report.contracts.json")["contract_revision"]["library_versions"]
            .clone();
    assert_eq!(cfg_verdict, "Safe", "{cfg_record}");
    assert_eq!(declaration(&cfg_record)["in_force"], true, "{cfg_record}");
    assert_eq!(
        declaration(&cfg_record)["audited_version"],
        "2.5.0",
        "{cfg_record}"
    );

    // 3. Without `-I`: default search path sees system 2.3.1 != pinned 2.5.0 -> Pending.
    let (verdict, record) = fixture.contracts_run("no-include", &[], true, None);
    assert_eq!(verdict, "Pending", "{record}");
    assert_eq!(declaration(&record)["in_force"], false, "{record}");
    assert_eq!(
        declaration(&record)["reason"],
        "library-version-changed",
        "{record}"
    );
    assert_eq!(declaration(&record)["audited_version"], "2.3.1", "{record}");
    assert_eq!(
        record["configurations"], "clang-default-search-path",
        "{record}"
    );

    // 4. `-D` flags are forwarded to the probe alongside `-I`.
    let (verdict, record) = fixture.contracts_run(
        "conditional-defined",
        &["-I", "conditional", "-DUSE_BUNDLED_MINOR"],
        true,
        None,
    );
    assert_eq!(verdict, "Safe", "{record}");
    assert_eq!(declaration(&record)["audited_version"], "2.5.0", "{record}");
    let (verdict, record) =
        fixture.contracts_run("conditional-undefined", &["-I", "conditional"], true, None);
    assert_eq!(verdict, "Pending", "{record}");
    assert_eq!(
        declaration(&record)["reason"],
        "library-version-changed",
        "{record}"
    );
    assert_eq!(declaration(&record)["audited_version"], "2.9.0", "{record}");

    // 5. `QCORE_LIBRARY_VERSION_COMPILE_DATABASE` still overrides explicit flags.
    let (verdict, record) =
        fixture.contracts_run("override-db", &["-I", "bundled"], true, Some("plain.json"));
    assert_eq!(verdict, "Pending", "{record}");
    assert_eq!(
        declaration(&record)["reason"],
        "library-version-changed",
        "{record}"
    );
    assert_eq!(declaration(&record)["audited_version"], "2.3.1", "{record}");
    assert!(
        record["configurations"]
            .as_str()
            .unwrap()
            .starts_with(&format!("override {VARIABLE}: compile-database:")),
        "{record}"
    );
}

/// Negative controls: version mismatch, out-of-range version, and missing
/// header under `-I` all fail closed (`Pending` / `Unknown`, never `Safe`).
#[test]
fn contracts_route_probe_fails_closed_on_mismatch_out_of_range_and_missing_header() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new();

    // 1. Version mismatch in bundled `-I` (3.0.0 != pinned 2.5.0) -> Pending.
    let (verdict, record) = fixture.contracts_run("bundled-mismatch", &["-I", "other"], true, None);
    assert_eq!(verdict, "Pending", "{record}");
    assert_eq!(declaration(&record)["in_force"], false, "{record}");
    assert_eq!(
        declaration(&record)["reason"],
        "library-version-changed",
        "{record}"
    );
    assert_eq!(declaration(&record)["audited_version"], "3.0.0", "{record}");

    // 2. Out-of-range version in bundled `-I` (1.0.0 < since 2.0) -> Unknown.
    let (verdict, record) =
        fixture.contracts_run("bundled-out-of-range", &["-I", "out_of_range"], true, None);
    assert_eq!(verdict, "Unknown", "{record}");
    assert_eq!(declaration(&record)["in_force"], false, "{record}");
    assert_eq!(
        declaration(&record)["reason"],
        "library-version-out-of-range",
        "{record}"
    );
    assert_eq!(declaration(&record)["audited_version"], "1.0.0", "{record}");

    // 3. Missing header in bundled `-I` (no system fallback) -> Unknown.
    let (verdict, record) =
        fixture.contracts_run("bundled-missing", &["-I", "empty_inc"], false, None);
    assert_eq!(verdict, "Unknown", "{record}");
    assert_eq!(declaration(&record)["in_force"], false, "{record}");
    assert_eq!(
        declaration(&record)["reason"],
        "library-version-unreadable",
        "{record}"
    );
    assert!(
        declaration(&record)["audited_version"].is_null(),
        "{record}"
    );
}
