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

//! Card `PIN-RECORDS-ABI-DISAGREEING-DECLARATION` (FQ-49): `quirin-audit pin`
//! and `quirin-audit pin --check` run the declared-ABI comparison of each
//! pinned resource declaration against the C prototype/definition sites at the
//! reviewed revision and refuse/flag any disagreement fail-closed.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::c_identity::SourceTree;
use qcore_audit::contract_revision::{
    ContractLock, LOCK_FILE, LOCK_VERSION, PinnedEntry, ReviewedIdentity, ReviewedSource,
};
use qcore_contract::contract_loader::load_resource_contract_files;
use qcore_contract::contract_revision::declared_texts;
use qcore_schemas::contract::PlatformScope;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Workspace(PathBuf);

impl Workspace {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-pin-abi-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("contracts")).unwrap();
        Self(root)
    }

    fn write_src(&self, rel: &str, text: &str) {
        let path = self.0.join("src").join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn write_contract(&self, rel: &str, text: &str) {
        let path = self.0.join("contracts").join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn pin(&self, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&self.0)
            .args(["pin", "--source-root", "src", "--modules", "contracts"])
            .args(extra)
            .output()
            .unwrap()
    }

    fn lock_path(&self) -> PathBuf {
        self.0.join("contracts").join(LOCK_FILE)
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// FQ-49 negative & positive control: a three-formal contract over a
/// one-formal C prototype (`flb_output_thread_pool_flush`) is refused by `pin`
/// without writing a lock; updating the contract to one formal is admitted and
/// passes `pin --check`.
#[test]
fn pin_refuses_fq49_arity_disagreement_and_admits_matching_prototype() {
    let ws = Workspace::new("fq49-arity");
    ws.write_src(
        "include/flb_output_thread.h",
        "struct flb_output_dispatch;\n\
         int flb_output_thread_pool_flush(struct flb_output_dispatch *dispatch);\n",
    );
    ws.write_src(
        "src/flb_output_thread.c",
        "#include \"../include/flb_output_thread.h\"\n\
         int flb_output_thread_pool_flush(struct flb_output_dispatch *dispatch)\n\
         {\n\
             return dispatch ? 0 : -1;\n\
         }\n",
    );
    ws.write_contract(
        "thread_pool.qv",
        "module contract;\n\n\
         extern fn flb_output_thread_pool_flush(\n\
             task: ptr<mut, u8>,\n\
             out_ins: ptr<mut, u8>,\n\
             config: ptr<mut, u8>\n\
         ) -> i32\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(task);\n\
             ensures normal resource_borrowed(out_ins);\n\
             ensures normal resource_borrowed(config);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );

    let refused = ws.pin(&[]);
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(
        refused.status.code(),
        Some(2),
        "stdout: {}\nstderr: {stderr}",
        String::from_utf8_lossy(&refused.stdout)
    );
    assert!(
        stderr.contains("abi-arity-disagreement"),
        "expected abi-arity-disagreement in stderr, got: {stderr}"
    );
    assert!(
        !ws.lock_path().exists(),
        "refused pin must not write contracts.lock"
    );

    // Positive control: fix the declaration to match the one-formal prototype.
    ws.write_contract(
        "thread_pool.qv",
        "module contract;\n\n\
         extern fn flb_output_thread_pool_flush(dispatch: ptr<mut, u8>) -> i32\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(dispatch);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let ok = ws.pin(&[]);
    assert!(
        ok.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&ok.stdout),
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(ws.lock_path().is_file());

    let checked = ws.pin(&["--check"]);
    assert!(
        checked.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&checked.stdout),
        String::from_utf8_lossy(&checked.stderr)
    );
}

/// Negative control for `pin --check`: a pre-existing lock that already hashes
/// the one-formal source beside a three-formal contract (the exact FQ-49 lock
/// state) is flagged and rejected by `pin --check` with exit code 1.
#[test]
fn pin_check_flags_existing_lock_with_abi_disagreement() {
    let ws = Workspace::new("check-stale-abi");
    ws.write_src(
        "flb_output_thread.h",
        "struct flb_output_dispatch;\n\
         int flb_output_thread_pool_flush(struct flb_output_dispatch *dispatch);\n",
    );
    let contract_path = ws.0.join("contracts/thread_pool.qv");
    ws.write_contract(
        "thread_pool.qv",
        "module contract;\n\n\
         extern fn flb_output_thread_pool_flush(\n\
             task: ptr<mut, u8>,\n\
             out_ins: ptr<mut, u8>,\n\
             config: ptr<mut, u8>\n\
         ) -> i32\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(task);\n\
             ensures normal resource_borrowed(out_ins);\n\
             ensures normal resource_borrowed(config);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );

    // Synthesize a pre-card lock whose hashes match both the 3-formal contract
    // text and the 1-formal source site.
    let loaded = load_resource_contract_files(&[contract_path]).unwrap();
    let declared = declared_texts(loaded.source_assumptions()).unwrap();
    assert_eq!(declared.len(), 1);
    let tree = SourceTree::read(&ws.0.join("src")).unwrap();
    let sites = tree.sites(&BTreeSet::from(["flb_output_thread_pool_flush".to_owned()]));
    let lock = ContractLock {
        lock_version: LOCK_VERSION,
        generated_by: "quirin-audit pin".into(),
        note: "synthetic pre-card lock".into(),
        owner: "contracts".into(),
        normalisation: qcore_audit::c_identity::NORMALISATION.into(),
        fluent_bit_revision: None,
        pinned: vec![PinnedEntry {
            function: "flb_output_thread_pool_flush".into(),
            platform_scope: PlatformScope::default(),
            module: "thread_pool.qv".into(),
            contract_sha256: declared[0].contract_sha256.clone(),
            pinned_at: Some("2026-12-15T00:00:00Z".into()),
            identities: vec![ReviewedIdentity {
                reviewed_at: vec![ReviewedSource::of(&tree)],
                sites: sites["flb_output_thread_pool_flush"].clone(),
            }],
            derivation: None,
        }],
        flexible: Vec::new(),
        tip: Vec::new(),
        library_versions: BTreeMap::new(),
    };
    fs::write(ws.lock_path(), lock.to_text().unwrap()).unwrap();

    let checked = ws.pin(&["--check"]);
    let stdout = String::from_utf8_lossy(&checked.stdout);
    assert_eq!(
        checked.status.code(),
        Some(1),
        "stdout: {stdout}\nstderr: {}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(
        stdout.contains("abi-arity-disagreement"),
        "expected abi-arity-disagreement in stdout, got: {stdout}"
    );
    assert!(
        stdout.contains("1 ABI disagreement(s)"),
        "expected ABI disagreement summary in stdout, got: {stdout}"
    );
}

/// Negative controls for return type, parameter type, and variadic
/// disagreements during `pin`.
#[test]
fn pin_refuses_return_type_parameter_type_and_variadic_disagreements() {
    // 1. Return type disagreement: C returns `void *`, contract declares `unit`.
    let ws = Workspace::new("return-type");
    ws.write_src("a.h", "void *alloc_item(void);\n");
    ws.write_contract(
        "a.qv",
        "module contract;\n\n\
         extern fn alloc_item() -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let out = ws.pin(&[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "stderr: {stderr}");
    assert!(stderr.contains("abi-return-type-disagreement"), "{stderr}");
    assert!(!ws.lock_path().exists());

    // 2. Parameter type disagreement: swapped `(int, struct item *)` vs `(ptr, i32)`.
    let ws = Workspace::new("param-type");
    ws.write_src(
        "b.h",
        "struct item;\nvoid take_item(int n, struct item *p);\n",
    );
    ws.write_contract(
        "b.qv",
        "module contract;\n\n\
         extern fn take_item(p: ptr<mut, u8>, n: i32) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(p);\n\
             ensures normal resource_borrowed(n);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let out = ws.pin(&[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "stderr: {stderr}");
    assert!(
        stderr.contains("abi-parameter-type-disagreement"),
        "{stderr}"
    );
    assert!(!ws.lock_path().exists());

    // 3. Variadic disagreement: non-variadic C function with variadic tail clause.
    let ws = Workspace::new("variadic");
    ws.write_src("c.h", "int log_msg(const char *fmt);\n");
    ws.write_contract(
        "c.qv",
        "module contract;\n\n\
         extern fn log_msg(fmt: ptr<const, u8>) -> i32\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_variadic_data_tail();\n\
             ensures normal resource_borrowed(fmt);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let out = ws.pin(&[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "stderr: {stderr}");
    assert!(stderr.contains("abi-variadic-disagreement"), "{stderr}");
    assert!(!ws.lock_path().exists());
}

/// Unpreprocessed export macros and external typedefs do not cause false
/// refusals when arity and readable types agree, yet still refuse arity drift.
#[test]
fn pin_handles_unpreprocessed_macros_without_false_refusal_and_still_catches_arity_drift() {
    let ws = Workspace::new("macros");
    ws.write_src("m.h", "FLB_EXPORT flb_sds_t mk_buf(struct ctx *c);\n");
    ws.write_contract(
        "m.qv",
        "module contract;\n\n\
         extern fn mk_buf(c: ptr<mut, u8>, extra: i32) -> ptr<mut, u8>\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(c);\n\
             ensures normal resource_borrowed(extra);\n\
             ensures normal resource_return_owned(nullable);\n\
         };\n",
    );
    let refused = ws.pin(&[]);
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(2), "stderr: {stderr}");
    assert!(stderr.contains("abi-arity-disagreement"), "{stderr}");

    ws.write_contract(
        "m.qv",
        "module contract;\n\n\
         extern fn mk_buf(c: ptr<mut, u8>) -> ptr<mut, u8>\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(c);\n\
             ensures normal resource_return_owned(nullable);\n\
         };\n",
    );
    let ok = ws.pin(&[]);
    assert!(
        ok.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&ok.stdout),
        String::from_utf8_lossy(&ok.stderr)
    );
}

/// Conditional `#ifdef _WIN32` / `#else` prototypes admit matching
/// platform-scoped declarations while refusing a declaration that matches
/// neither branch.
#[test]
fn pin_admits_conditional_platform_prototypes_and_refuses_unmatched_override() {
    let ws = Workspace::new("platform-ifdef");
    ws.write_src(
        "h.h",
        "#ifdef _WIN32\n\
         int h_op(long long h);\n\
         #else\n\
         int h_op(int h);\n\
         #endif\n",
    );
    ws.write_contract(
        "h.qv",
        "module contract;\n\n\
         extern fn h_op(h: i32) -> i32\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(h);\n\
             ensures normal resource_return_none();\n\
         };\n\n\
         [[quant #platform Windows]]\n\
         extern fn h_op(h: isize) -> i32\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(h);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let ok = ws.pin(&[]);
    assert!(
        ok.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&ok.stdout),
        String::from_utf8_lossy(&ok.stderr)
    );

    // Now break the Windows override so it matches neither branch.
    ws.write_contract(
        "h.qv",
        "module contract;\n\n\
         extern fn h_op(h: i32) -> i32\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(h);\n\
             ensures normal resource_return_none();\n\
         };\n\n\
         [[quant #platform Windows]]\n\
         extern fn h_op(h: ptr<mut, u8>) -> i32\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(h);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let refused = ws.pin(&[]);
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(2), "stderr: {stderr}");
    assert!(
        stderr.contains("abi-parameter-type-disagreement"),
        "{stderr}"
    );
}
