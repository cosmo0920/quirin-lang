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

//! Card **LINKER-SYNC-CENSUS**: end-to-end verification that
//! `quirin-audit current --function-linker`:
//! 1. Discharges verified `10p`/`10q` sync calls via `sync_prepass` /
//!    `RunSyncFacts` (positive case).
//! 2. Fails closed (`Unknown`) when a `10p`/`10q` sync call is not discharged
//!    by `sync_prepass` (negative case).
//! 3. Digests `RunSyncFacts` into the gate/manifest digest so a cached `.qc`
//!    manifest for an unchanged TU is never reused across differing sync facts.
//! 4. Fails closed to a refused `UnitGate` (`Unknown`) in an isolated worker
//!    when `RunSyncFacts` is missing, mismatched, or supplied without a digest.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_c_gateway::ClangIdentity;
use qcore_c_gateway::audit_ir_store::{MAX_OBJECT_BYTES, ObjectId};
use qcore_c_gateway::function_fragment::BinaryFragmentStore;
use qcore_c_gateway::function_linker::LinkAuditReport;
use qcore_c_gateway::sync_run_facts::{RunSyncFacts, SiteDecision};
use qcore_schemas::verdict::Verdict;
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
            eprintln!("skipping Clang-dependent linker-sync-census test: {reason}");
            None
        }
    }
}

/// Minimal Windows-types-safe `10q` contract module for `pthread_cond_init` /
/// `pthread_cond_destroy` plus `mk_utils_worker_spawn` / `unlink` (no hosted
/// headers or plain `long`).
const SYNC_CONTRACTS: &str = r#"
module contract;

extern fn pthread_cond_init(cond: ptr<mut, u8>, attr: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    requires resource_thread_sync(cond, cond_init);
    ensures normal resource_borrowed(cond);
    ensures normal resource_borrowed(attr);
    ensures normal resource_return_none();
};

extern fn pthread_cond_destroy(cond: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    requires resource_thread_sync(cond, cond_destroy);
    ensures normal resource_borrowed(cond);
    ensures normal resource_return_none();
};

extern fn mk_utils_worker_spawn(cb: ptr<const, u8>, arg: ptr<mut, u8>, tid: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(cb);
    ensures normal resource_borrowed(arg);
    ensures normal resource_borrowed(tid);
    ensures normal resource_return_none();
};

extern fn unlink(path: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(path);
    ensures normal resource_return_none();
};
"#;

/// Caller unit: spawns `worker_entry` and then destroys `b.cond`.
/// Whether `pthread_cond_destroy` is discharged depends on `worker_entry`'s
/// body in `src/worker.c`.
const CALLER_SRC: &str = r#"
typedef unsigned int pthread_t;
typedef struct { int locked; } pthread_mutex_t;
typedef struct { int waiting; } pthread_cond_t;

struct box {
    pthread_mutex_t mutex;
    pthread_cond_t cond;
    int done;
};

int pthread_cond_init(pthread_cond_t *cond, const void *attr);
int pthread_cond_destroy(pthread_cond_t *cond);
int mk_utils_worker_spawn(void (*func)(void *), void *arg, pthread_t *tid);
int unlink(const char *path);
void worker_entry(void *data);

void test_case(void)
{
    pthread_t tid;
    struct box b;

    pthread_cond_init(&b.cond, 0);
    mk_utils_worker_spawn(worker_entry, &b, &tid);
    unlink("fixture.log");
    pthread_cond_destroy(&b.cond);
}
"#;

/// Worker body that does NOT touch `data` (so `test_case`'s
/// `pthread_cond_destroy` is discharged by `sync_prepass`).
const IDLE_WORKER_SRC: &str = r#"
void worker_entry(void *data)
{
    int i = 0;

    (void) data;
    while (i < 10) {
        i++;
    }
}
"#;

/// Worker body that touches `struct box *b = data; b->done = 1;` while running
/// (so `test_case`'s `pthread_cond_destroy` is refused by `sync_prepass`).
const RETAINING_WORKER_SRC: &str = r#"
typedef struct { int locked; } pthread_mutex_t;
typedef struct { int waiting; } pthread_cond_t;

struct box {
    pthread_mutex_t mutex;
    pthread_cond_t cond;
    int done;
};

void worker_entry(void *data)
{
    struct box *b = (struct box *) data;

    b->done = 1;
}
"#;

fn git(directory: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
}

struct SyncFixture {
    root: PathBuf,
    checkout: PathBuf,
    database: PathBuf,
    profile: PathBuf,
    contracts_manifest: PathBuf,
    fragments_dir: PathBuf,
}

impl Drop for SyncFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl SyncFixture {
    fn new(driver: &Path, worker_src: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-linker-sync-census-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let checkout = root.join("checkout");
        fs::create_dir_all(checkout.join("src")).unwrap();
        fs::write(checkout.join("src/caller.c"), CALLER_SRC).unwrap();
        fs::write(checkout.join("src/worker.c"), worker_src).unwrap();

        git(&checkout, &["init", "--quiet"]);
        git(&checkout, &["add", "src"]);
        git(
            &checkout,
            &[
                "-c",
                "user.name=Sync Fixture",
                "-c",
                "user.email=sync@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "Initial sync fixture",
            ],
        );

        let contracts_dir = root.join("contracts");
        fs::create_dir_all(&contracts_dir).unwrap();
        fs::write(contracts_dir.join("pthread_sync.qv"), SYNC_CONTRACTS).unwrap();
        let contracts_manifest = contracts_dir.join("manifest.json");
        fs::write(
            &contracts_manifest,
            serde_json::to_string_pretty(&json!({
                "schema_version": "qcore-resource-contracts/1",
                "modules": ["pthread_sync.qv"]
            }))
            .unwrap(),
        )
        .unwrap();

        let profile = root.join("profile.json");
        fs::write(
            &profile,
            serde_json::to_string_pretty(&json!({
                "schema_version": "qcore-source-profile/1",
                "profile_name": "sync-census-fixture",
                "contracts_manifest": contracts_manifest.to_string_lossy(),
                "groups": [
                    {
                        "library": "sync-fixture",
                        "files": ["src/caller.c", "src/worker.c"]
                    }
                ]
            }))
            .unwrap(),
        )
        .unwrap();

        let database = root.join("compile_commands.json");
        let caller_file = checkout.join("src/caller.c");
        let worker_file = checkout.join("src/worker.c");
        let driver_str = driver.to_string_lossy();
        fs::write(
            &database,
            serde_json::to_string_pretty(&json!([
                {
                    "directory": checkout.to_string_lossy(),
                    "command": format!("{driver_str} -std=c11 -c {}", caller_file.display()),
                    "file": caller_file.to_string_lossy()
                },
                {
                    "directory": checkout.to_string_lossy(),
                    "command": format!("{driver_str} -std=c11 -c {}", worker_file.display()),
                    "file": worker_file.to_string_lossy()
                }
            ]))
            .unwrap(),
        )
        .unwrap();

        let fragments_dir = root.join("fragments");
        Self {
            root,
            checkout,
            database,
            profile,
            contracts_manifest,
            fragments_dir,
        }
    }

    fn update_worker(&self, worker_src: &str) {
        fs::write(self.checkout.join("src/worker.c"), worker_src).unwrap();
        git(&self.checkout, &["add", "src/worker.c"]);
        git(
            &self.checkout,
            &[
                "-c",
                "user.name=Sync Fixture",
                "-c",
                "user.email=sync@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "Update worker",
            ],
        );
    }

    fn run_function_linker(&self, report_path: &Path) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .args([
                "current",
                "--checkout",
                self.checkout.to_str().unwrap(),
                "--compile-db",
                self.database.to_str().unwrap(),
                "--profile",
                self.profile.to_str().unwrap(),
                "--contracts-manifest",
                self.contracts_manifest.to_str().unwrap(),
                "--function-linker",
                self.fragments_dir.to_str().unwrap(),
                "--diagnostic-report",
                report_path.to_str().unwrap(),
                "--jobs",
                "1",
            ])
            .output()
            .unwrap()
    }
}

fn find_function_verdict(report: &LinkAuditReport, func_name: &str) -> Verdict {
    report
        .functions
        .values()
        .find(|f| f.function == func_name)
        .unwrap_or_else(|| {
            panic!(
                "missing function `{func_name}` in report: {:?}",
                report.functions.keys().collect::<Vec<_>>()
            )
        })
        .verdict
}

#[test]
fn function_linker_discharges_verified_10q_sync_call() {
    let Some(driver) = clang() else {
        return;
    };
    let fixture = SyncFixture::new(&driver, IDLE_WORKER_SRC);
    let report_path = fixture.root.join("report-safe.json");
    let output = fixture.run_function_linker(&report_path);
    assert!(
        output.status.success(),
        "expected function-linker run to succeed for discharged 10q site:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: LinkAuditReport = serde_json::from_slice(&fs::read(&report_path).unwrap()).unwrap();
    assert_eq!(find_function_verdict(&report, "test_case"), Verdict::Safe);
    assert_eq!(report.verdict, Verdict::Safe);
}

#[test]
fn function_linker_fails_closed_on_undischarged_10q_sync_call() {
    let Some(driver) = clang() else {
        return;
    };
    let fixture = SyncFixture::new(&driver, RETAINING_WORKER_SRC);
    let report_path = fixture.root.join("report-unknown.json");
    let output = fixture.run_function_linker(&report_path);
    assert!(
        !output.status.success(),
        "expected function-linker run to fail closed for undischarged 10q site:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: LinkAuditReport = serde_json::from_slice(&fs::read(&report_path).unwrap()).unwrap();
    assert_eq!(
        find_function_verdict(&report, "test_case"),
        Verdict::Unknown,
        "undischarged 10q call must stay Unknown fail-closed"
    );
    assert_eq!(report.verdict, Verdict::Unknown);
}

#[test]
fn function_linker_invalidates_cached_manifest_when_sync_facts_change() {
    let Some(driver) = clang() else {
        return;
    };
    // Run 1: idle worker -> `test_case` is Safe and its `.qc` manifest is cached.
    let fixture = SyncFixture::new(&driver, IDLE_WORKER_SRC);
    let report_1_path = fixture.root.join("report-1.json");
    let out_1 = fixture.run_function_linker(&report_1_path);
    assert!(
        out_1.status.success(),
        "run 1 failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&out_1.stdout),
        String::from_utf8_lossy(&out_1.stderr)
    );
    let report_1: LinkAuditReport =
        serde_json::from_slice(&fs::read(&report_1_path).unwrap()).unwrap();
    assert_eq!(find_function_verdict(&report_1, "test_case"), Verdict::Safe);

    // Mutate ONLY `src/worker.c` (leaving `src/caller.c` byte-identical) so the
    // whole-program sync census now refuses `test_case`'s `pthread_cond_destroy`.
    // Re-running against the SAME `fragments_dir` must NOT reuse `src/caller.c`'s
    // cached Safe gate.
    fixture.update_worker(RETAINING_WORKER_SRC);
    let report_2_path = fixture.root.join("report-2.json");
    let out_2 = fixture.run_function_linker(&report_2_path);
    assert!(
        !out_2.status.success(),
        "run 2 must fail closed when sync facts change:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&out_2.stdout),
        String::from_utf8_lossy(&out_2.stderr)
    );
    let report_2: LinkAuditReport =
        serde_json::from_slice(&fs::read(&report_2_path).unwrap()).unwrap();
    assert_eq!(
        find_function_verdict(&report_2, "test_case"),
        Verdict::Unknown,
        "cached manifest for unchanged caller.c must not be reused across differing RunSyncFacts"
    );
}

#[test]
fn isolated_worker_fails_closed_when_sync_facts_missing_or_mismatched() {
    let Some(driver) = clang() else {
        return;
    };
    let root = std::env::temp_dir().join(format!(
        "qcore-linker-sync-worker-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&root).unwrap();
    let unit = root.join("unit.c");
    fs::write(&unit, "int pure_ok(int x) { return x + 1; }\n").unwrap();

    let compiler = serde_json::to_value(ClangIdentity::capture().unwrap()).unwrap();
    let facts_a = RunSyncFacts::from_verdicts(
        [],
        [(
            "test_case",
            "pthread_cond_destroy",
            SiteDecision::Discharged,
        )],
        ["10q-condvar-join-census".to_owned()],
    );
    let facts_b = RunSyncFacts::from_verdicts(
        [],
        [("test_case", "pthread_cond_destroy", SiteDecision::Refused)],
        ["10q-condvar-join-census".to_owned()],
    );
    let digest_a = facts_a.digest().unwrap();
    let facts_b_path = root.join("facts_b.json");
    fs::write(&facts_b_path, serde_json::to_vec(&facts_b).unwrap()).unwrap();

    let cases: [(&str, Option<String>, Option<PathBuf>, &str); 3] = [
        (
            "missing",
            Some(digest_a.clone()),
            None,
            "missing sync pre-pass facts",
        ),
        (
            "mismatch",
            Some(digest_a),
            Some(facts_b_path.clone()),
            "sync pre-pass facts digest mismatch",
        ),
        (
            "unexpected",
            None,
            Some(facts_b_path),
            "unexpected sync pre-pass facts without digest",
        ),
    ];

    let bin = env!("CARGO_BIN_EXE_quirin-audit");
    for (label, sync_facts_sha256, sync_facts_file, expected_reason) in cases {
        let fragments_dir = root.join(format!("fragments-{label}"));
        let req_path = root.join(format!("req-{label}.json"));
        let parity = qcore_audit::linker_parity::UnitParityContext {
            library: "sync-fixture".to_owned(),
            file: "unit.c".to_owned(),
            revision: "deadbeef".to_owned(),
            compiler: compiler.clone(),
            dependencies: BTreeMap::new(),
            source_profile_sha256: "0000".to_owned(),
            plugin_links_sha256: None,
            sync_facts_sha256,
        };
        let req = qcore_audit::link_audit::UnitExtractRequest {
            unit_label: "unit.c".to_owned(),
            file: unit.clone(),
            directory: root.clone(),
            command: format!("{} -std=c11 -c {}", driver.display(), unit.display()),
            task_digest: qcore_audit::linker_parity::gate_digest(&parity),
            contracts_file: None,
            plugin_links_file: None,
            sync_facts_file,
            parity: Some(parity),
        };
        fs::write(&req_path, serde_json::to_vec(&req).unwrap()).unwrap();

        let out = Command::new(bin)
            .args([
                "extract",
                "--out-dir",
                fragments_dir.to_str().unwrap(),
                "--unit-request",
                req_path.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "worker ({label}) failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let receipt: qcore_audit::link_audit::UnitExtractReceipt =
            serde_json::from_slice(out.stdout.trim_ascii()).unwrap();
        let store = BinaryFragmentStore::new(&fragments_dir, MAX_OBJECT_BYTES).unwrap();
        let manifest = store
            .read_manifest(&ObjectId::try_from(receipt.manifest_id).unwrap())
            .unwrap();
        let unit_gate = manifest
            .unit_gate
            .expect("worker must emit a refused UnitGateRecord");
        assert_eq!(
            unit_gate.verdict,
            Verdict::Unknown,
            "case `{label}` must fail closed to Unknown"
        );
        assert!(
            unit_gate
                .reason
                .as_deref()
                .is_some_and(|r| r.contains(expected_reason)),
            "case `{label}` expected reason containing `{expected_reason}`, got {:?}",
            unit_gate.reason
        );
        for entry in &manifest.functions {
            let frag = store.read_function(&entry.fragment_id).unwrap();
            let typed = frag
                .typed_audit
                .expect("gated fragment must carry typed_audit");
            assert_eq!(
                typed.verdict,
                Verdict::Unknown,
                "case `{label}` refused gate must floor every function to Unknown"
            );
        }
    }

    let _ = fs::remove_dir_all(&root);
}
