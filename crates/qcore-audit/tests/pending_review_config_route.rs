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

//! Card W45-REVIEW-CONFIG-ROUTE-SECTION: the configured `quirin-audit CONFIG.json`
//! route publishes the `pending_human_review` section in `.assumptions.json` and
//! prints its console tally, matching `quirin-audit current` and
//! `quirin-audit contracts`.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_contract::profile_loader::sha256_hex;
use serde_json::{Value, json};

static NEXT: AtomicUsize = AtomicUsize::new(0);

// Synthetic API with no upstream source to pin against, so its contracts bind
// by name (`revision flexible`).
const PENDING: &str = "module contract;\n\
extern fn alloc() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn dispose(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    requires resource_revision(flexible);\n\
    ensures normal resource_review_pending(resource_released(p, nonnull), \"frees p?\", \"owner\");\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe: uses only `unsigned char *` and `void` at contract positions.
const SOURCE: &str = "unsigned char *alloc(void);\n\
void dispose(unsigned char *p);\n\
void held(void) { unsigned char *p = alloc(); dispose(p); }\n\
void quiet(void) { return; }\n";

struct Fixture(PathBuf);

impl Fixture {
    fn new(contracts: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-config-pending-review-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("checkout/src")).unwrap();
        fs::write(root.join("checkout/src/unit.c"), SOURCE).unwrap();
        for args in [
            vec!["init", "--quiet"],
            vec!["add", "src/unit.c"],
            vec![
                "-c",
                "user.name=Audit Fixture",
                "-c",
                "user.email=audit@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "Pinned pending-review fixture",
            ],
        ] {
            let output = Command::new("git")
                .current_dir(root.join("checkout"))
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        let commit = Command::new("git")
            .current_dir(root.join("checkout"))
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap();
        let commit = String::from_utf8(commit.stdout).unwrap().trim().to_owned();
        fs::create_dir_all(root.join("profiles/sample")).unwrap();
        fs::write(root.join("alloc.qv"), contracts).unwrap();
        fs::write(
            root.join("contracts.json"),
            json!({"schema_version": 1, "modules": ["alloc.qv"]}).to_string(),
        )
        .unwrap();
        let library = json!({
            "pin": "sample",
            "source_roots": [{"root": "src", "selection": "top_level"}],
            "audited_files": [{"path": "src/unit.c", "sha256": sha256_hex(SOURCE.as_bytes())}],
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
        });
        fs::write(
            root.join("profiles/sample/profile.json"),
            json!({
                "schema_version": 1,
                "source_set": "sample",
                "pins": {
                    "sample": {
                        "git_commit": commit,
                        "clean_paths": [],
                        "description": "configured pending-review fixture"
                    }
                },
                "libraries": {"sample": library},
                "resource_contract_manifest": "../../contracts.json",
                "provider_manifests": [],
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join("compile_commands.json"),
            json!([{
                "directory": root.join("checkout"),
                "file": "src/unit.c",
                "arguments": ["cc", "-std=c11", "-c", "src/unit.c", "-o", "unit.o"]
            }])
            .to_string(),
        )
        .unwrap();
        fs::write(
            root.join("audit.json"),
            json!({
                "schema_version": 1,
                "profile_directory": "profiles/sample",
                "checkout": "checkout",
                "compile_database": "compile_commands.json",
                "libraries": ["sample"],
                "report": "output/report.json",
            })
            .to_string(),
        )
        .unwrap();
        Self(root)
    }

    fn run(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&self.0)
            .arg(self.0.join("audit.json"))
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

fn stdout(output: &Output) -> String {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn clang_available() -> bool {
    if qcore_c_gateway::clang_command().is_ok() {
        return true;
    }
    eprintln!("skipping Clang-dependent configured pending-review test");
    false
}

#[test]
fn configured_route_publishes_pending_human_review_and_console_tally() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new(PENDING);
    let console = stdout(&fixture.run());
    assert!(
        console.contains(
            "pending human review: 1 declaration(s), 1 marker(s); 1 function(s) and 1 call \
             site(s) held Pending (awaiting-human-review); 0 marker(s) must be rewritten before \
             acceptance"
        ),
        "{console}"
    );
    let report = fixture.read("output/report.json");
    let unit = &report["units"][0];
    assert_eq!(unit["status"], "Pending");
    assert_eq!(unit["reason_code"], "awaiting-human-review");

    let assumptions = fixture.read("output/report.assumptions.json");
    let section = &assumptions["pending_human_review"];
    assert_eq!(section["reason_code"], "awaiting-human-review");
    assert_eq!(section["declarations"], 1);
    assert_eq!(section["markers"], 1);
    assert_eq!(section["rewrite_markers"], 0);
    assert_eq!(section["held_functions"], 1);
    assert_eq!(section["held_call_sites"], 1);
    let entry = &section["entries"][0];
    assert_eq!(entry["function"], "dispose");
    assert_eq!(entry["scope"], "clause");
    assert_eq!(
        entry["clause"],
        "ensures normal resource_released(p, nonnull)"
    );
    assert_eq!(entry["reason"], "frees p?");
    assert_eq!(entry["owner"], "owner");
    assert_eq!(entry["category"], "acceptable-as-written-after-review");
    assert!(
        entry["module"].as_str().unwrap().ends_with("alloc.qv"),
        "{entry}"
    );
    assert_eq!(
        entry["module_sha256"],
        qcore_schemas::sha256_hex(PENDING.as_bytes())
    );
    assert_eq!(entry["held_functions"], 1);
    assert_eq!(entry["held_call_sites"], 1);

    let functions = unit["functions"].as_array().unwrap();
    let held = functions
        .iter()
        .find(|function| function["function"] == "held")
        .unwrap();
    assert_eq!(held["status"], "Pending");
    assert_eq!(
        held["review_holds"],
        json!([{
            "declaration": "dispose",
            "module": entry["module"],
            "scope": "clause",
            "clause": "ensures normal resource_released(p, nonnull)",
            "reason": "frees p?",
            "owner": "owner",
            "category": "acceptable-as-written-after-review",
            "reason_code": "awaiting-human-review",
        }])
    );
    let quiet = functions
        .iter()
        .find(|function| function["function"] == "quiet")
        .unwrap();
    assert!(quiet.get("review_holds").is_none(), "{quiet}");
}

#[test]
fn configured_route_without_pending_reviews_publishes_explicit_zeros() {
    if !clang_available() {
        return;
    }
    let bare = PENDING.replace(
        "resource_review_pending(resource_released(p, nonnull), \"frees p?\", \"owner\")",
        "resource_released(p, nonnull)",
    );
    let fixture = Fixture::new(&bare);
    let console = stdout(&fixture.run());
    assert!(
        console.contains(
            "pending human review: 0 declaration(s), 0 marker(s); 0 function(s) and 0 call \
             site(s) held Pending (awaiting-human-review); 0 marker(s) must be rewritten before \
             acceptance"
        ),
        "{console}"
    );
    assert_eq!(
        fixture.read("output/report.json")["units"][0]["status"],
        "Safe"
    );
    let section = &fixture.read("output/report.assumptions.json")["pending_human_review"];
    assert_eq!(section["reason_code"], "awaiting-human-review");
    assert_eq!(section["declarations"], 0);
    assert_eq!(section["markers"], 0);
    assert_eq!(section["rewrite_markers"], 0);
    assert_eq!(section["held_functions"], 0);
    assert_eq!(section["held_call_sites"], 0);
    assert_eq!(section["entries"], json!([]));
}
