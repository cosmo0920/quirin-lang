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

//! Card **W47-PIN-MISMATCH-ROW-REASON**: every published function row holding
//! a contract-pin-mismatch call (`contract-pin-mismatch`, `Pending`) names
//! each withheld declaration and its concrete mismatch reason (`no-lock`,
//! `not-in-lock`, `contract-changed`, `source-changed`) in `pin_holds`, and
//! omits `pin_holds` when every pin matches or no call is held.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

static NEXT: AtomicUsize = AtomicUsize::new(0);

const CONTRACTS_V1: &str = "module contract;\n\
extern fn pin_alloc() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn pin_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n";

const CONTRACTS_V2_FREE_CHANGED: &str = "module contract;\n\
extern fn pin_alloc() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn pin_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";

const SOURCE_V1: &str = "\
unsigned char *pin_alloc(void);\n\
void pin_free(unsigned char *p);\n\
\n\
void use_both(void) {\n\
    unsigned char *p = pin_alloc();\n\
    pin_free(p);\n\
}\n\
\n\
void quiet(void) {\n\
    return;\n\
}\n";

const SOURCE_V2_FREE_CHANGED: &str = "\
unsigned char *pin_alloc(void);\n\
void pin_free(unsigned char *ptr);\n\
\n\
void use_both(void) {\n\
    unsigned char *p = pin_alloc();\n\
    pin_free(p);\n\
}\n\
\n\
void quiet(void) {\n\
    return;\n\
}\n";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-pin-mismatch-row-reason-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("contracts")).unwrap();
        fs::write(root.join("src/api.c"), SOURCE_V1).unwrap();
        fs::write(root.join("contracts/api.qv"), CONTRACTS_V1).unwrap();
        fs::write(
            root.join("manifest.json"),
            "{\"schema_version\": 1, \"modules\": [\"contracts/api.qv\"]}\n",
        )
        .unwrap();
        Self(root)
    }

    fn quirin(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn pin(&self, extra: &[&str]) -> Output {
        let mut args = vec!["pin", "--source-root", "src", "--modules", "contracts"];
        args.extend_from_slice(extra);
        self.quirin(&args)
    }

    fn audit(&self, report: &str) -> Output {
        self.quirin(&[
            "contracts",
            "--source-root",
            "src",
            "--contract-manifest",
            "manifest.json",
            "--report",
            report,
        ])
    }

    fn read(&self, path: &str) -> Value {
        serde_json::from_slice(&fs::read(self.0.join(path)).unwrap()).unwrap()
    }

    fn function_row(&self, report_path: &str, name: &str) -> Value {
        let report = self.read(report_path);
        report["units"][0]["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|function| function["function"] == name)
            .unwrap()
            .clone()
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

fn clang_available() -> bool {
    if qcore_c_gateway::clang_command().is_ok() {
        return true;
    }
    assert!(
        std::env::var_os("QCORE_CLANG").is_none(),
        "explicit QCORE_CLANG is invalid"
    );
    eprintln!("skipping Clang-dependent pin-mismatch-row-reason test");
    false
}

#[test]
fn pin_holds_names_all_four_mismatch_reasons_and_is_omitted_when_pins_match() {
    if !clang_available() {
        return;
    }
    let fixture = Fixture::new();

    // 1. no-lock: no contracts.lock exists yet; both calls are held, and the
    // first refused statement on the path (`pin_alloc`) is recorded with
    // `reason: "no-lock"` and `lock: null`.
    succeeded(&fixture.audit("out/no-lock.json"));
    let row = fixture.function_row("out/no-lock.json", "use_both");
    assert_eq!(row["status"], "Pending");
    let holds = row["pin_holds"].as_array().unwrap();
    assert!(!holds.is_empty(), "{row}");
    assert_eq!(holds[0]["declaration"], "pin_alloc");
    assert_eq!(holds[0]["reason"], "no-lock");
    assert_eq!(holds[0]["lock"], Value::Null);
    assert_eq!(holds[0]["reason_code"], "contract-pin-mismatch");
    assert!(
        holds[0]["detail"]
            .as_str()
            .unwrap()
            .contains("contracts.lock"),
        "{holds:?}"
    );
    let quiet = fixture.function_row("out/no-lock.json", "quiet");
    assert_eq!(quiet["status"], "Safe");
    assert!(quiet.get("pin_holds").is_none(), "{quiet}");

    // 2. not-in-lock: pin only `pin_alloc`; `pin_free` is missing from the lock.
    succeeded(&fixture.pin(&["--function", "pin_alloc"]));
    succeeded(&fixture.audit("out/not-in-lock.json"));
    let row = fixture.function_row("out/not-in-lock.json", "use_both");
    assert_eq!(row["status"], "Pending");
    let holds = row["pin_holds"].as_array().unwrap();
    assert_eq!(holds.len(), 1, "{holds:?}");
    assert_eq!(holds[0]["declaration"], "pin_free");
    assert_eq!(holds[0]["reason"], "not-in-lock");
    assert!(
        holds[0]["lock"]
            .as_str()
            .unwrap()
            .ends_with("contracts.lock")
    );
    assert_eq!(holds[0]["reason_code"], "contract-pin-mismatch");
    assert!(
        holds[0]["detail"]
            .as_str()
            .unwrap()
            .contains("no pinned entry"),
        "{holds:?}"
    );

    // 3. all pins match: pin both functions -> Safe and no `pin_holds` member.
    succeeded(&fixture.pin(&[]));
    succeeded(&fixture.audit("out/matched.json"));
    let row = fixture.function_row("out/matched.json", "use_both");
    assert_eq!(row["status"], "Safe");
    assert!(row.get("pin_holds").is_none(), "{row}");

    // 4. contract-changed: edit `pin_free`'s contract text without re-pinning.
    fs::write(
        fixture.0.join("contracts/api.qv"),
        CONTRACTS_V2_FREE_CHANGED,
    )
    .unwrap();
    succeeded(&fixture.audit("out/contract-changed.json"));
    let row = fixture.function_row("out/contract-changed.json", "use_both");
    assert_eq!(row["status"], "Pending");
    let holds = row["pin_holds"].as_array().unwrap();
    assert_eq!(holds.len(), 1, "{holds:?}");
    assert_eq!(holds[0]["declaration"], "pin_free");
    assert_eq!(holds[0]["reason"], "contract-changed");
    assert!(
        holds[0]["lock"]
            .as_str()
            .unwrap()
            .ends_with("contracts.lock")
    );
    assert_eq!(holds[0]["reason_code"], "contract-pin-mismatch");
    assert!(
        holds[0]["detail"]
            .as_str()
            .unwrap()
            .contains("contract text changed"),
        "{holds:?}"
    );

    // 5. source-changed: restore contract text, mutate `pin_free`'s source site.
    fs::write(fixture.0.join("contracts/api.qv"), CONTRACTS_V1).unwrap();
    fs::write(fixture.0.join("src/api.c"), SOURCE_V2_FREE_CHANGED).unwrap();
    succeeded(&fixture.audit("out/source-changed.json"));
    let row = fixture.function_row("out/source-changed.json", "use_both");
    assert_eq!(row["status"], "Pending");
    let holds = row["pin_holds"].as_array().unwrap();
    assert_eq!(holds.len(), 1, "{holds:?}");
    assert_eq!(holds[0]["declaration"], "pin_free");
    assert_eq!(holds[0]["reason"], "source-changed");
    assert!(
        holds[0]["lock"]
            .as_str()
            .unwrap()
            .ends_with("contracts.lock")
    );
    assert_eq!(holds[0]["reason_code"], "contract-pin-mismatch");
    assert!(
        holds[0]["detail"].as_str().unwrap().contains("api.c"),
        "{holds:?}"
    );
}
