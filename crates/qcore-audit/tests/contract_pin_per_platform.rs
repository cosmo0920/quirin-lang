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

//! Card CONTRACT-PIN-PER-PLATFORM (contract spec §C06.2): a pin is the review
//! of one declaration. A function's default declaration and its
//! `[[quant #platform ...]]` override each need their own matching entry, are
//! withheld alone, and are never dropped or admitted through each other.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::contract_revision::{ContractLock, LOCK_FILE, ModuleOwners, apply_pins};
use qcore_contract::contract_loader::{
    check_source_assumptions, load_resource_contract_files, load_resource_contract_sources,
};
use qcore_contract::contract_revision::{declared_texts, target_identity};
use qcore_schemas::contract::{DeclarationKey, PlatformScope, ResourceContracts};
use qcore_schemas::contract_revision::PinMismatchReason::{self, ContractChanged, NotInLock};
use serde_json::{Value, json};

static NEXT: AtomicUsize = AtomicUsize::new(0);

const LINUX: &str = "x86_64-pc-linux-gnu";
const WINDOWS: &str = "x86_64-pc-windows-msvc";

/// Two functions, `h_close` and `h_poll`, on handles of type `ty`.
fn module(scope: &str, ty: &str) -> String {
    format!(
        "module contract;\n\n{scope}extern fn h_close(h: {ty}) -> i32\ncontract {{\n    \
         requires resource_contract_v1;\n    ensures normal resource_released(h, valid);\n    \
         ensures normal resource_kind(h, descriptor);\n    \
         ensures normal resource_return_none();\n}};\n\n\
         {scope}extern fn h_poll(h: {ty}) -> i32\ncontract {{\n    \
         requires resource_contract_v1;\n    ensures normal resource_borrowed(h);\n    \
         ensures normal resource_return_none();\n}};\n"
    )
}

const WINDOWS_SCOPE: &str = "[[quant #platform Windows]]\n";

/// `src/h.c`, `contracts/close.qv` (the defaults) and
/// `contracts/win32_close.qv` (the overrides).
struct Tree(PathBuf);

impl Tree {
    fn unpinned() -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-pin-per-platform-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("contracts")).unwrap();
        fs::write(
            root.join("src/h.c"),
            "#ifdef _WIN32\n\
             int h_close(long long h) { return (int)h; }\n\
             int h_poll(long long h) { return (int)h; }\n\
             #else\n\
             int h_close(int h) { return h; }\n\
             int h_poll(int h) { return h; }\n\
             #endif\n",
        )
        .unwrap();
        let tree = Self(root);
        tree.write("close.qv", &module("", "i32"));
        tree.write("win32_close.qv", &module(WINDOWS_SCOPE, "isize"));
        tree
    }

    fn new() -> Self {
        let tree = Self::unpinned();
        succeeded(&tree.pin(&["--source-root", "src"]));
        tree
    }

    fn write(&self, module: &str, text: &str) {
        fs::write(self.0.join("contracts").join(module), text).unwrap();
    }

    /// Reword `h_close` in one module: a changed contract text.
    fn reword(&self, module: &str) {
        let path = self.0.join("contracts").join(module);
        let text = fs::read_to_string(&path).unwrap();
        let reworded = text.replacen("resource_released(h, valid)", "resource_borrowed(h)", 1);
        let reworded =
            reworded.replacen("    ensures normal resource_kind(h, descriptor);\n", "", 1);
        assert_ne!(text, reworded);
        fs::write(path, reworded).unwrap();
    }

    fn pin(&self, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quirin-audit"))
            .current_dir(&self.0)
            .args(["pin", "--modules", "contracts"])
            .args(extra)
            .output()
            .unwrap()
    }

    fn lock_path(&self) -> PathBuf {
        self.0.join("contracts").join(LOCK_FILE)
    }

    fn lock(&self) -> ContractLock {
        ContractLock::read(&self.lock_path()).unwrap()
    }

    fn edit_lock(&self, edit: impl FnOnce(&mut Vec<Value>)) {
        let mut lock: Value = serde_json::from_slice(&fs::read(self.lock_path()).unwrap()).unwrap();
        edit(lock["pinned"].as_array_mut().unwrap());
        fs::write(self.lock_path(), serde_json::to_vec_pretty(&lock).unwrap()).unwrap();
    }

    fn drop_entry(&self, key: &DeclarationKey) {
        self.edit_lock(|pinned| {
            let before = pinned.len();
            pinned.retain(|entry| entry_key(entry) != *key);
            assert_eq!(pinned.len() + 1, before, "{key}");
        });
    }

    /// The environment an audit of `src` analyses with.
    fn evaluated(&self) -> ResourceContracts {
        let contracts = self.0.join("contracts");
        let modules = ["close.qv", "win32_close.qv"].map(|module| contracts.join(module));
        let modules = modules
            .into_iter()
            .filter(|module| module.is_file())
            .collect::<Vec<_>>();
        let mut contracts = load_resource_contract_files(&modules).unwrap();
        apply_pins(
            &mut contracts,
            &ModuleOwners::default(),
            &self.0.join("src"),
        )
        .unwrap();
        contracts
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn entry_key(entry: &Value) -> DeclarationKey {
    let scope = entry
        .get("platform_scope")
        .map(|scope| serde_json::from_value::<PlatformScope>(scope.clone()).unwrap())
        .unwrap_or_default();
    DeclarationKey::new(entry["function"].as_str().unwrap(), &scope)
}

fn succeeded(output: &Output) {
    assert!(output.status.success(), "{output:?}");
}

fn default_of(function: &str) -> DeclarationKey {
    DeclarationKey::default_of(function)
}

fn windows(function: &str) -> DeclarationKey {
    DeclarationKey::new(function, &PlatformScope::parse_label("nt").unwrap())
}

/// Why `h_close` is not in force under each target (Linux, Windows). The
/// specialised environments replay, and `h_poll` always stands.
fn standing(contracts: &ResourceContracts) -> [Option<PinMismatchReason>; 2] {
    check_source_assumptions(contracts).unwrap();
    [LINUX, WINDOWS].map(|triple| {
        let target = contracts.specialize_for_target(triple);
        check_source_assumptions(&target).unwrap();
        assert!(target.functions().contains_key("h_poll"), "{triple}");
        let withheld = target.pin_mismatch().get("h_close");
        assert_eq!(
            target.functions().contains_key("h_close"),
            withheld.is_none(),
            "{triple}"
        );
        withheld.map(|withheld| withheld.reason)
    })
}

/// The defect: the lock held the override's review alone, under the bare
/// name, and a Linux audit kept the unreviewed default in force.
#[test]
fn an_override_s_review_never_admits_the_default() {
    let tree = Tree::new();
    tree.edit_lock(|pinned| {
        // As the lock was written when a pin was a name: the override's entry
        // last, so the default's was replaced.
        pinned.retain(|entry| entry.get("platform_scope").is_some());
        for entry in pinned {
            entry.as_object_mut().unwrap().remove("platform_scope");
        }
    });
    let contracts = tree.evaluated();
    let linux = contracts.specialize_for_target(LINUX);
    assert!(!linux.functions().contains_key("h_close"));
    assert_eq!(linux.pin_mismatch()["h_close"].reason, ContractChanged);
    // Nor is an entry without a scope read as the scoped review it was.
    let windows = contracts.specialize_for_target(WINDOWS);
    assert!(!windows.functions().contains_key("h_close"));
    let withheld = &windows.pin_mismatch()["h_close"];
    assert_eq!(withheld.reason, NotInLock);
    assert!(
        withheld
            .detail
            .contains("before pins were kept per platform"),
        "{}",
        withheld.detail
    );
}

#[test]
fn each_declaration_stands_by_its_own_pin() {
    let both = Tree::new();
    assert_eq!(standing(&both.evaluated()), [None, None]);

    let default_changed = Tree::new();
    default_changed.reword("close.qv");
    assert_eq!(
        standing(&default_changed.evaluated()),
        [Some(ContractChanged), None]
    );

    let override_changed = Tree::new();
    override_changed.reword("win32_close.qv");
    assert_eq!(
        standing(&override_changed.evaluated()),
        [None, Some(ContractChanged)]
    );

    let default_missing = Tree::new();
    default_missing.drop_entry(&default_of("h_close"));
    assert_eq!(
        standing(&default_missing.evaluated()),
        [Some(NotInLock), None]
    );

    let override_missing = Tree::unpinned();
    override_missing.reword("win32_close.qv");
    succeeded(&override_missing.pin(&["--source-root", "src"]));
    override_missing.drop_entry(&windows("h_close"));
    let contracts = override_missing.evaluated();
    assert_eq!(standing(&contracts), [None, Some(NotInLock)]);
    // The hold carries the override's own contract, not the default's.
    let target = contracts.specialize_for_target(WINDOWS);
    assert_ne!(
        target.pin_mismatch()["h_close"].contract,
        contracts.functions()["h_close"]
    );

    // A changed source voids both reviews of the function: they share it.
    let source_changed = Tree::new();
    fs::write(
        source_changed.0.join("src/h.c"),
        "#ifdef _WIN32\n\
         int h_close(long long h) { return (int)h + 1; }\n\
         int h_poll(long long h) { return (int)h; }\n\
         #else\n\
         int h_close(int h) { return h + 1; }\n\
         int h_poll(int h) { return h; }\n\
         #endif\n",
    )
    .unwrap();
    let changed = Some(PinMismatchReason::SourceChanged);
    assert_eq!(standing(&source_changed.evaluated()), [changed, changed]);
}

const LEAN: &str = include_str!("../../../proof/QCore/ContractRevisionMode.lean");

/// Every row of Lean's `platformVectors`, evaluated on a real tree and lock.
#[test]
fn lean_platform_vectors_match_the_evaluation() {
    let table = LEAN
        .split_once("def platformVectors")
        .and_then(|(_, rest)| rest.split_once(":= ["))
        .and_then(|(_, rest)| rest.split_once("\n]"))
        .expect("the table")
        .0;
    let rows = table
        .lines()
        .map(|line| line.trim().trim_end_matches(',').trim_matches(['(', ')']))
        .filter(|line| !line.is_empty())
        .map(|line| line.split(", ").collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 9);
    for row in rows {
        let tree = Tree::new();
        for (entry, module, key) in [
            (row[0], "close.qv", default_of("h_close")),
            (row[1], "win32_close.qv", windows("h_close")),
        ] {
            match entry {
                ".good" => {}
                ".changed" => tree.reword(module),
                ".missing" => tree.drop_entry(&key),
                other => panic!("unknown entry {other}"),
            }
        }
        let admitted = standing(&tree.evaluated()).map(|reason| reason.is_none().to_string());
        assert_eq!(admitted.each_ref().map(String::as_str), row[2..], "{row:?}");
    }
}

/// Every row of Lean's `platformOnlyVectors`: `h_close` with a Windows
/// declaration and no default one, under Linux, Windows and no known target.
/// On the base of card PLATFORM-ONLY-DECLARATION-SCOPE the first row stood
/// under Linux by its own pin.
#[test]
fn lean_platform_only_vectors_match_the_evaluation() {
    let table = LEAN
        .split_once("def platformOnlyVectors")
        .and_then(|(_, rest)| rest.split_once(":= ["))
        .and_then(|(_, rest)| rest.split_once("\n]"))
        .expect("the table")
        .0;
    let rows = table
        .lines()
        .map(|line| line.trim().trim_end_matches(',').trim_matches(['(', ')']))
        .filter(|line| !line.is_empty())
        .map(|line| line.split(", ").collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 3);
    for row in rows {
        let tree = Tree::unpinned();
        fs::remove_file(tree.0.join("contracts/close.qv")).unwrap();
        succeeded(&tree.pin(&["--source-root", "src"]));
        match row[0] {
            ".good" => {}
            ".changed" => tree.reword("win32_close.qv"),
            ".missing" => tree.drop_entry(&windows("h_close")),
            other => panic!("unknown entry {other}"),
        }
        let contracts = tree.evaluated();
        check_source_assumptions(&contracts).unwrap();
        assert!(contracts.functions().is_empty(), "{row:?}");
        let unknown = contracts.specialize_for_target(ResourceContracts::UNKNOWN_TARGET);
        assert_eq!(unknown.functions().len(), 0);
        for (triple, admitted) in [LINUX, WINDOWS, ResourceContracts::UNKNOWN_TARGET]
            .into_iter()
            .zip(&row[1..])
        {
            let target = contracts.specialize_for_target(triple);
            check_source_assumptions(&target).unwrap();
            let stands = target.contract("h_close").is_some();
            assert_eq!(stands.to_string(), *admitted, "{triple} {row:?}");
            // Outside its scope the declaration is not even a held one.
            let held = target.pin_mismatch().contains_key("h_close");
            assert_eq!(held, triple == WINDOWS && !stands, "{triple} {row:?}");
        }
    }
}

/// A hold record is data of the environment: one that carries a contract its
/// declaration does not state is refused, never replayed.
#[test]
fn a_forged_platform_hold_is_refused() {
    let tree = Tree::new();
    tree.drop_entry(&windows("h_close"));
    let contracts = tree.evaluated();
    let mut value = serde_json::to_value(&contracts).unwrap();
    let other = value["functions"]["h_poll"].clone();
    value["platform_functions"]["h_close"][0]["withheld"]["contract"] = other;
    let forged: ResourceContracts = serde_json::from_value(value).unwrap();
    assert!(check_source_assumptions(&forged).is_err());
}

#[test]
fn a_re_pin_keeps_every_sibling() {
    let tree = Tree::new();
    let keys = |lock: &ContractLock| lock.pinned.iter().map(|e| e.key()).collect::<Vec<_>>();
    let all = vec![
        default_of("h_close"),
        windows("h_close"),
        default_of("h_poll"),
        windows("h_poll"),
    ];
    let before = tree.lock();
    assert_eq!(keys(&before), all);

    // A changed override, re-pinned alone: its default's entry is untouched.
    tree.reword("win32_close.qv");
    let output = tree.pin(&[
        "--source-root",
        "src",
        "--function",
        "h_close",
        "--platform",
        "nt",
    ]);
    succeeded(&output);
    let after = tree.lock();
    assert_eq!(keys(&after), all);
    for (old, new) in before.pinned.iter().zip(&after.pinned) {
        assert_eq!(old == new, new.key() != windows("h_close"), "{}", new.key());
    }
    // A name that has no declaration for the platform is refused.
    assert!(
        !tree
            .pin(&[
                "--source-root",
                "src",
                "--function",
                "h_close",
                "--platform",
                "linux"
            ])
            .status
            .success()
    );
    // A whole-lock run and the check read both.
    succeeded(&tree.pin(&["--source-root", "src"]));
    assert_eq!(keys(&tree.lock()), all);
    succeeded(&tree.pin(&["--source-root", "src", "--check"]));
    tree.drop_entry(&windows("h_close"));
    let output = tree.pin(&["--source-root", "src", "--check"]);
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        text.contains("x h_close [nt]: not in force (not-in-lock)"),
        "{text}"
    );
}

/// A lock written before the key was split: `pin` gives the override's entry
/// its scope with its identities and stamp, and `--restore-from` puts the
/// default's lost review back from the lock before it, word for word.
#[test]
fn a_lost_review_is_restored_from_the_earlier_lock() {
    let tree = Tree::unpinned();
    let overrides = tree.0.join("contracts/win32_close.qv");
    let text = fs::read_to_string(&overrides).unwrap();
    fs::remove_file(&overrides).unwrap();
    succeeded(&tree.pin(&[
        "--source-root",
        "src",
        "--pinned-at",
        "2026-01-01T00:00:00Z",
    ]));
    let earlier = tree.lock();
    fs::copy(tree.lock_path(), tree.0.join("earlier.lock")).unwrap();
    fs::write(&overrides, text).unwrap();
    succeeded(&tree.pin(&[
        "--source-root",
        "src",
        "--pinned-at",
        "2026-02-01T00:00:00Z",
    ]));
    let full = tree.lock();
    // The override's entries replaced the defaults' under the bare names.
    tree.edit_lock(|pinned| {
        pinned.retain(|entry| entry.get("platform_scope").is_some());
        for entry in pinned {
            entry.as_object_mut().unwrap().remove("platform_scope");
        }
    });
    succeeded(&tree.pin(&["--restore-from", "earlier.lock"]));
    let restored = tree.lock();
    assert_eq!(restored.pinned, full.pinned);
    for entry in &earlier.pinned {
        assert!(restored.pinned.contains(entry), "{}", entry.key());
    }
    // Nothing is left to restore, and a review of another text is no review.
    assert!(
        !tree
            .pin(&["--restore-from", "earlier.lock"])
            .status
            .success()
    );
    tree.reword("close.qv");
    tree.drop_entry(&default_of("h_close"));
    let output = tree.pin(&["--restore-from", "earlier.lock"]);
    assert!(!output.status.success());
    assert_eq!(tree.lock().pinned.len(), 3);
}

#[test]
fn a_lock_with_two_entries_of_one_declaration_is_refused() {
    let tree = Tree::new();
    tree.edit_lock(|pinned| {
        let twin = pinned[1].clone();
        pinned.insert(1, twin);
    });
    assert!(ContractLock::read(&tree.lock_path()).is_err());
    let tree = Tree::new();
    tree.edit_lock(|pinned| {
        pinned[1]["platform_scope"]["platforms"] = json!(["linux", "nt"]);
    });
    assert!(ContractLock::read(&tree.lock_path()).is_err());
}

/// Each declaration has its own revision mode, in either loading order.
#[test]
fn a_flexible_sibling_never_makes_a_declaration_flexible() {
    use qcore_schemas::contract_revision::RevisionMode::{Flexible, Pinned};
    let flexible = |text: String| {
        text.replace(
            "requires resource_contract_v1;",
            "requires resource_contract_v1;\n    requires resource_revision(flexible);",
        )
    };
    for (default_name, override_name) in [("a.qv", "b.qv"), ("b.qv", "a.qv")] {
        for default_flexible in [false, true] {
            let (default, scoped) = (module("", "i32"), module(WINDOWS_SCOPE, "isize"));
            let (default, scoped) = if default_flexible {
                (flexible(default), scoped)
            } else {
                (default, flexible(scoped))
            };
            let contracts = load_resource_contract_sources(&BTreeMap::from([
                (default_name.to_owned(), default),
                (override_name.to_owned(), scoped),
            ]))
            .unwrap();
            check_source_assumptions(&contracts).unwrap();
            let expected = if default_flexible {
                [Flexible, Pinned]
            } else {
                [Pinned, Flexible]
            };
            for (triple, mode) in [LINUX, WINDOWS].into_iter().zip(expected) {
                let target = contracts.specialize_for_target(triple);
                assert_eq!(target.revision_mode("h_close"), mode, "{triple}");
                check_source_assumptions(&target).unwrap();
            }
            let modes = declared_texts(contracts.source_assumptions())
                .unwrap()
                .iter()
                .filter(|declared| declared.key.function == "h_close")
                .map(|declared| declared.mode(&contracts))
                .collect::<Vec<_>>();
            assert_eq!(modes, expected);
        }
    }
}

/// A duplicate elsewhere sends the load through supersession, which must not
/// read a default and its override as rivals.
#[test]
fn supersession_does_not_decide_between_platforms() {
    let mut sources = BTreeMap::from([
        ("a.qv".to_owned(), module("", "i32")),
        ("b.qv".to_owned(), module(WINDOWS_SCOPE, "isize")),
    ]);
    let twin = "module contract;\nextern fn twin(h: i32) -> i32\ncontract {\n    \
                requires resource_contract_v1;\n    ensures normal resource_borrowed(h);\n    \
                ensures normal resource_return_none();\n};\n";
    sources.insert("c.qv".to_owned(), twin.to_owned());
    sources.insert("d.qv".to_owned(), twin.to_owned());
    let contracts = load_resource_contract_sources(&sources).unwrap();
    assert_eq!(
        contracts.contract_conflict().keys().collect::<Vec<_>>(),
        ["twin"]
    );
    assert!(contracts.functions().contains_key("h_close"));
    assert_eq!(contracts.platform_functions()["h_close"].len(), 1);
    // Two overrides for one platform are rivals, and the whole name is held.
    sources.insert("e.qv".to_owned(), module(WINDOWS_SCOPE, "usize"));
    let contracts = load_resource_contract_sources(&sources).unwrap();
    assert_eq!(
        contracts.contract_conflict()["h_close"].declarations.len(),
        3
    );
    assert!(!contracts.functions().contains_key("h_close"));
    assert!(contracts.platform_functions().is_empty());
}

/// A dependency's recorded identity covers every declaration of its target.
#[test]
fn a_target_identity_covers_every_sibling() {
    let (default, scoped) = (default_of("f"), windows("f"));
    let alone = target_identity([(&default, "aa")]);
    assert_eq!(alone.as_deref(), Some("aa"));
    let both = target_identity([(&scoped, "bb"), (&default, "aa")]).unwrap();
    assert_eq!(
        both,
        qcore_schemas::sha256_hex(b"f aa\nf [nt] bb\n"),
        "providers/contracts.py computes the same text"
    );
    assert_ne!(
        Some(both),
        target_identity([(&default, "aa"), (&scoped, "bc")])
    );
}

/// The guard: every declaration of every shipped resource view has its own
/// entry in its crate's committed lock, for its current text. The
/// declarations are counted from the generated inventory locks, which list
/// them module by module, so no table keyed by name stands between them and
/// the pins.
#[test]
fn every_shipped_declaration_has_its_own_review() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &Path| -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap_or_else(|e| panic!("{path:?}: {e}"))
    };
    let manifest_path = root.join("cycle19-resource-contracts.json");
    let contracts =
        qcore_contract::contract_loader::load_resource_contract_manifest(&manifest_path).unwrap();
    let owners =
        ModuleOwners::for_manifest(&manifest_path, &fs::read_to_string(&manifest_path).unwrap())
            .unwrap();
    let mut texts: BTreeMap<String, BTreeMap<DeclarationKey, String>> = BTreeMap::new();
    for declared in declared_texts(contracts.source_assumptions()).unwrap() {
        let owner = owners
            .lock_for(&declared.module)
            .1
            .expect("a crate's module");
        let digests = texts.entry(owner).or_default();
        digests.insert(declared.key, declared.contract_sha256);
    }
    let load_path_file = root.join("providers/contract-load-path.json");
    let providers = load_path_file.parent().unwrap();
    let load_path = read(&load_path_file);
    let mut siblings = BTreeSet::new();
    let mut total = 0;
    for krate in load_path["crates"].as_array().unwrap() {
        let name = krate["name"].as_str().unwrap();
        let view = krate["resource_view"].as_array().unwrap();
        if view.is_empty() {
            continue;
        }
        let directory = providers.join(name);
        let inventory = read(&directory.join("contract-inventory.lock"));
        let mut declared = Vec::new();
        for module in view {
            let file = &inventory["files"][module.as_str().unwrap()];
            for declaration in file["declarations"].as_array().unwrap() {
                let mut entry = declaration.clone();
                entry["function"] = declaration["name"].clone();
                declared.push(entry_key(&entry));
            }
        }
        declared.sort();
        let lock = ContractLock::read(&directory.join(LOCK_FILE)).unwrap();
        let mut entries = (lock.pinned.iter().map(|e| (e.key(), &e.contract_sha256)))
            .chain(lock.flexible.iter().map(|e| (e.key(), &e.contract_sha256)))
            .chain(lock.tip.iter().map(|e| (e.key(), &e.contract_sha256)))
            .collect::<Vec<_>>();
        entries.sort();
        for key in &declared {
            assert!(
                entries.iter().any(|(entry, _)| entry == key),
                "{name}: `{key}` has no review of its own; pin it after reviewing it"
            );
        }
        assert_eq!(declared.len(), entries.len(), "{name}");
        for (key, digest) in &entries {
            if let Some(text) = texts.get(name).and_then(|texts| texts.get(key)) {
                assert_eq!(*digest, text, "{name}: `{key}` changed since its review");
            }
        }
        siblings.extend(
            declared
                .windows(2)
                .filter(|pair| pair[0].function == pair[1].function)
                .map(|pair| pair[0].function.clone()),
        );
        total += declared.len();
    }
    // Not vacuous: the views do hold platform siblings.
    assert!(total > 1500, "{total}");
    for function in ["flb_net_accept", "flb_pipe_close", "accept", "socket"] {
        assert!(siblings.contains(function), "{function}: {siblings:?}");
    }
}

/// The same over every user crate of `user-crates-load-path.json`, which the
/// manifest the test above reads does not load
/// (`quirin-provider-miniz` states LP64 declarations). The lock's entries are
/// exactly the declarations of the modules it names, each at its current text.
/// Reads tracked files only, so no checker package has to be installed.
#[test]
fn every_user_crate_lock_lists_the_declarations_of_its_modules() {
    let providers = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../providers");
    let user: Value =
        serde_json::from_slice(&fs::read(providers.join("user-crates-load-path.json")).unwrap())
            .unwrap();
    let mut scoped = BTreeSet::new();
    let mut crates = 0;
    for settings in user["includes"].as_array().unwrap() {
        let (name, _) = settings.as_str().unwrap().split_once('/').unwrap();
        let directory = providers.join(name);
        crates += 1;
        let lock_path = directory.join(LOCK_FILE);
        let lock = ContractLock::read(&lock_path).unwrap();
        let entries = (lock
            .pinned
            .iter()
            .map(|e| (e.key(), &e.module, &e.contract_sha256)))
        .chain((lock.flexible.iter()).map(|e| (e.key(), &e.module, &e.contract_sha256)))
        .chain((lock.tip.iter()).map(|e| (e.key(), &e.module, &e.contract_sha256)))
        .map(|(key, module, digest)| (key, module.clone(), digest.clone()))
        .collect::<BTreeSet<_>>();
        let mut sources = BTreeMap::new();
        for (_, module, _) in &entries {
            let path = directory.join("contracts").join(module);
            let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            sources.insert(module.clone(), text);
        }
        let declared = declared_texts(&sources)
            .unwrap()
            .into_iter()
            .map(|text| (text.key, text.module, text.contract_sha256))
            .collect::<BTreeSet<_>>();
        let unlisted = declared.difference(&entries).collect::<Vec<_>>();
        let stale = entries.difference(&declared).collect::<Vec<_>>();
        assert!(
            unlisted.is_empty() && stale.is_empty(),
            "{name}: not in the lock: {unlisted:?}; in the lock but not declared so: {stale:?}"
        );
        if entries.iter().any(|(key, ..)| !key.scope.is_unrestricted()) {
            scoped.insert(name.to_owned());
        }
    }
    // Not vacuous: user crates are read, and one of them has scoped entries.
    assert!(crates > 10, "{crates}");
    assert!(scoped.contains("quirin-provider-miniz"), "{scoped:?}");
}

/// Card PLATFORM-ONLY-DECLARATION-SCOPE: a unit's rows name the declaration
/// of its own target, so a Linux-only one is recorded under Linux.
#[test]
fn a_row_names_the_declaration_of_its_own_target() {
    use qcore_c_gateway::c_frontend_identity::CTargetTriple;
    use qcore_c_gateway::legacy_c::{
        C11TranslationUnit, CFrontendFlag, CPreprocessorOption, LegacyFunctionScope,
        prepare_translation_unit,
    };
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let sources = std::collections::BTreeMap::from([(
        "linux.qv".to_owned(),
        "module contract;\n[[quant #platform Linux]]\nextern fn l_touch(p: ptr<mut, u8>) -> unit\n\
         contract {\n    requires resource_contract_v1;\n    \
         ensures normal resource_borrowed(p);\n    ensures normal resource_return_none();\n};\n"
            .to_owned(),
    )]);
    let contracts =
        qcore_contract::contract_loader::load_resource_contract_sources(&sources).unwrap();
    for (triple, status, named) in [
        ("x86_64-pc-linux-gnu", "Safe", true),
        ("x86_64-pc-windows-msvc", "Unknown", false),
    ] {
        let unit = C11TranslationUnit {
            source: "void l_touch(void *p);\nvoid touches(void *p) { l_touch(p); }\n",
            preprocessor_options: vec![CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(
                CTargetTriple::parse(triple).unwrap(),
            ))],
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        };
        let mut report = qcore_audit::report::AuditReport::new("fixture-revision");
        qcore_audit::projection::project_unit(
            "fixture",
            "touches.c",
            &unit,
            prepare_translation_unit(&unit).inventory(),
            &contracts,
            &mut report,
            &mut Default::default(),
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!("qcore-row-target-{}", std::process::id()));
        report.write(&path).unwrap();
        let written: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        let row = &written["units"][0]["functions"][0];
        assert_eq!(row["status"], status, "{triple}: {row}");
        let declarations = row["contract_dependencies"]["declarations"].as_array();
        let names = declarations.is_some_and(|names| names.iter().any(|name| name == "l_touch"));
        assert_eq!(names, named, "{triple}: {row}");
    }
}
