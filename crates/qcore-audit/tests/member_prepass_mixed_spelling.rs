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

//! Card **MEMBER-PREPASS-MIXED-SPELLING** (gateway rule 12n, amended in place):
//! canonical path normalization in `member_prepass` ensures that:
//!
//! 1. `TokensAbsent` evidence files are deduplicated and ordered by located
//!    path while keeping the first spelled path for publication, so symlinked
//!    or relative compile-database spellings mixed with a canonical
//!    `source_root` never read a file twice or change which file a dropped
//!    exclusion cites first;
//! 2. scope exclusion matching uses located paths, so canonical, relative, and
//!    symlinked spellings agree while an escaping symlink placed under an
//!    excluded directory is never falsely excluded;
//! 3. escaping or uncanonicalizable generator sources and CMake link lines are
//!    refused fail-closed (the exclusion is dropped).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::compile_db::CompileEntry;
use qcore_audit::member_prepass::{
    self, Evidence, Outside, Scope, dedupe_evidence_files, matching_outside_index,
};
use qcore_schemas::contract::ResourceContracts;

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
            eprintln!("skipping Clang-dependent member-prepass test: {reason}");
            None
        }
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-member-prepass-mixed-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root.canonicalize().unwrap())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Minimal LLP64-safe contract invoking a function-pointer member so
/// `member_prepass::run` executes its token closure and scope re-check.
fn member_contracts() -> ResourceContracts {
    const MODULE: &str = "\
module contract;
extern fn dispatch_cb(h: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_callback_member_invoked(h, cb_holder.on_event);
    ensures normal resource_return_none();
};
";
    qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
        "mixed_spelling.qv".into(),
        MODULE.into(),
    )]))
    .expect("member contract loads")
}

#[test]
fn dedupe_evidence_files_orders_by_located_path_and_keeps_first_spelling() {
    let scratch = Scratch::new("dedupe");
    // Choose directory names so the symlink `aaa_old` sorts before `zzz_real`:
    // raw-spelling sort would invert the order of `a.h` and `b.h`.
    let real = scratch.path().join("zzz_real");
    fs::create_dir_all(real.join("src")).unwrap();
    fs::create_dir_all(real.join("build")).unwrap();
    fs::write(real.join("src/a.h"), "int a_decl;\n").unwrap();
    fs::write(real.join("src/b.h"), "int b_decl;\n").unwrap();

    let rel_a = real.join("build").join("../src/a.h");
    let raw = vec![real.join("src/b.h"), rel_a.clone(), real.join("src/a.h")];
    let deduped = dedupe_evidence_files(raw);
    assert_eq!(deduped.len(), 2);
    assert_eq!(deduped[0].located, real.join("src/a.h"));
    assert_eq!(deduped[0].spelled, rel_a);
    assert_eq!(deduped[1].located, real.join("src/b.h"));
    assert_eq!(deduped[1].spelled, real.join("src/b.h"));

    #[cfg(unix)]
    {
        let old = scratch.path().join("aaa_old");
        std::os::unix::fs::symlink(&real, &old).unwrap();
        let mixed = dedupe_evidence_files(vec![
            old.join("src/b.h"),
            real.join("src/a.h"),
            real.join("src/b.h"),
            old.join("build").join("../src/a.h"),
        ]);
        assert_eq!(mixed.len(), 2);
        // Ordered strictly by located path (`a.h` before `b.h`), despite
        // `aaa_old/src/b.h` sorting lexicographically before `zzz_real/src/a.h`.
        assert_eq!(mixed[0].located, real.join("src/a.h"));
        assert_eq!(mixed[0].spelled, real.join("src/a.h"));
        assert_eq!(mixed[1].located, real.join("src/b.h"));
        // First spelled path seen for `b.h` is preserved for publication.
        assert_eq!(mixed[1].spelled, old.join("src/b.h"));
    }
}

#[test]
fn matching_outside_index_agrees_across_spellings_and_refuses_escaping_symlinks() {
    let scratch = Scratch::new("match");
    let real = scratch.path().join("zzz_real");
    let outside_dir = scratch.path().join("outside");
    fs::create_dir_all(real.join("lib/gen")).unwrap();
    fs::create_dir_all(real.join("src")).unwrap();
    fs::create_dir_all(real.join("build")).unwrap();
    fs::create_dir_all(&outside_dir).unwrap();
    fs::write(
        real.join("lib/gen/unit.c"),
        "int gen_unit(void) { return 0; }\n",
    )
    .unwrap();
    fs::write(
        real.join("src/other.c"),
        "int other_unit(void) { return 0; }\n",
    )
    .unwrap();
    fs::write(
        outside_dir.join("evil.c"),
        "int evil_unit(void) { return 0; }\n",
    )
    .unwrap();

    let scope = [Outside {
        fragment: "/lib/gen/".into(),
        why: "generated unit".into(),
        evidence: Evidence::TokensAbsent {
            sources: Vec::new(),
            generated: BTreeSet::new(),
        },
    }];

    // Canonical and relative spellings agree.
    assert_eq!(
        matching_outside_index(&real.join("lib/gen/unit.c"), &scope),
        Some(0)
    );
    assert_eq!(
        matching_outside_index(&real.join("build").join("../lib/gen/unit.c"), &scope),
        Some(0)
    );
    // Unmatched file returns None.
    assert_eq!(
        matching_outside_index(&real.join("src/other.c"), &scope),
        None
    );

    #[cfg(unix)]
    {
        let old = scratch.path().join("aaa_old");
        std::os::unix::fs::symlink(&real, &old).unwrap();
        // Symlinked checkout and relative traversal through symlink both match.
        assert_eq!(
            matching_outside_index(&old.join("lib/gen/unit.c"), &scope),
            Some(0)
        );
        assert_eq!(
            matching_outside_index(&old.join("build").join("../lib/gen/unit.c"), &scope),
            Some(0)
        );
        // An escaping symlink placed inside `/lib/gen/` resolves to `/outside/evil.c`,
        // which does not match `/lib/gen/` and is therefore never falsely excluded.
        std::os::unix::fs::symlink(outside_dir.join("evil.c"), real.join("lib/gen/escape.c"))
            .unwrap();
        assert_eq!(
            matching_outside_index(&real.join("lib/gen/escape.c"), &scope),
            None
        );
        assert_eq!(
            matching_outside_index(&old.join("lib/gen/escape.c"), &scope),
            None
        );
    }
}

#[test]
fn prepass_tokens_absent_first_cited_file_is_invariant_across_mixed_spellings() {
    let Some(clang) = clang() else { return };
    let compiler = clang.to_string_lossy().replace('\\', "/");
    let scratch = Scratch::new("prepass");
    let real = scratch.path().join("zzz_real");
    fs::create_dir_all(real.join("src")).unwrap();
    fs::create_dir_all(real.join("lib/gen")).unwrap();
    fs::create_dir_all(real.join("build")).unwrap();

    // Host unit defining the record whose member is invoked.
    fs::write(
        real.join("src/host.c"),
        "struct cb_holder { void (*on_event)(void); };\n\
         static void noop(void) {}\n\
         void init_holder(struct cb_holder *h) { h->on_event = noop; }\n",
    )
    .unwrap();
    // Two files under `lib/gen/` that both name the pre-pass token `cb_holder`:
    // `a_token.h` sorts before `z_unit.c` by located path, even when `z_unit.c`
    // is spelled under `aaa_old/...` and `a_token.h` is discovered under `zzz_real/...`.
    fs::write(
        real.join("lib/gen/a_token.h"),
        "int on_event_marker(int cb_holder);\n",
    )
    .unwrap();
    fs::write(
        real.join("lib/gen/z_unit.c"),
        "int z_mentions_token(int cb_holder) { return cb_holder; }\n",
    )
    .unwrap();

    let contracts = member_contracts();
    let scope = Scope {
        evidence_revision: Some("test-rev".into()),
        outside: vec![Outside {
            fragment: "/lib/gen/z_unit.c".into(),
            why: "generated helper".into(),
            evidence: Evidence::TokensAbsent {
                sources: vec!["lib/gen".into()],
                generated: BTreeSet::new(),
            },
        }],
    };

    let run_with_entries =
        |host_dir: &Path, host_file: PathBuf, gen_dir: &Path, gen_file: PathBuf| {
            let host_cmd = format!(
                "\"{compiler}\" -std=c11 -c \"{}\"",
                host_file.to_string_lossy().replace('\\', "/")
            );
            let gen_cmd = format!(
                "\"{compiler}\" -std=c11 -c \"{}\"",
                gen_file.to_string_lossy().replace('\\', "/")
            );
            let entries = vec![
                CompileEntry {
                    directory: host_dir.to_path_buf(),
                    command: host_cmd,
                    file: host_file,
                },
                CompileEntry {
                    directory: gen_dir.to_path_buf(),
                    command: gen_cmd,
                    file: gen_file,
                },
            ];
            member_prepass::run(&entries, &contracts, &scope, Some(&real), 1)
                .expect("pre-pass runs for member-invoking contract")
        };

    // 1. Canonical spelling.
    let canonical = run_with_entries(
        &real,
        real.join("src/host.c"),
        &real,
        real.join("lib/gen/z_unit.c"),
    );
    let canonical_dropped = canonical.section["scope"]["dropped"]
        .as_object()
        .expect("dropped map");
    assert_eq!(canonical_dropped.len(), 1, "{canonical_dropped:?}");
    let canonical_reason = canonical_dropped.values().next().unwrap().as_str().unwrap();
    assert!(
        canonical_reason.contains("a_token.h"),
        "expected located-first file `a_token.h`, got: {canonical_reason}"
    );

    // 2. Relative (`build/../...`) spelling.
    let relative = run_with_entries(
        &real.join("build"),
        real.join("build").join("../src/host.c"),
        &real.join("build"),
        real.join("build").join("../lib/gen/z_unit.c"),
    );
    let relative_dropped = relative.section["scope"]["dropped"]
        .as_object()
        .expect("dropped map");
    assert_eq!(relative_dropped.len(), 1, "{relative_dropped:?}");
    let relative_reason = relative_dropped.values().next().unwrap().as_str().unwrap();
    assert!(
        relative_reason.contains("a_token.h"),
        "expected located-first file `a_token.h` under relative spelling, got: {relative_reason}"
    );

    // 3. Mixed spelling: compile database via symlink `aaa_old` while
    //    `source_root` is canonical `zzz_real`.
    #[cfg(unix)]
    {
        let old = scratch.path().join("aaa_old");
        std::os::unix::fs::symlink(&real, &old).unwrap();
        let mixed = run_with_entries(
            &old,
            old.join("src/host.c"),
            &old,
            old.join("lib/gen/z_unit.c"),
        );
        let mixed_dropped = mixed.section["scope"]["dropped"]
            .as_object()
            .expect("dropped map");
        assert_eq!(mixed_dropped.len(), 1, "{mixed_dropped:?}");
        let mixed_reason = mixed_dropped.values().next().unwrap().as_str().unwrap();
        assert!(
            mixed_reason.contains("a_token.h"),
            "mixed spelling must still cite located-first `a_token.h`, got: {mixed_reason}"
        );
    }
}

#[test]
fn escaping_or_missing_evidence_paths_are_refused_fail_closed() {
    let Some(clang) = clang() else { return };
    let compiler = clang.to_string_lossy().replace('\\', "/");
    let scratch = Scratch::new("fail-closed");
    let real = scratch.path().join("checkout");
    let outside_dir = scratch.path().join("outside");
    fs::create_dir_all(real.join("src")).unwrap();
    fs::create_dir_all(real.join("lib/gen")).unwrap();
    fs::create_dir_all(real.join("build/sub")).unwrap();
    fs::create_dir_all(&outside_dir).unwrap();

    fs::write(
        real.join("src/host.c"),
        "struct cb_holder { void (*on_event)(void); };\n\
         static void noop(void) {}\n\
         void init_holder(struct cb_holder *h) { h->on_event = noop; }\n",
    )
    .unwrap();
    // Clean files that name no token; exclusion would hold if paths were not rejected.
    fs::write(
        real.join("lib/gen/clean.c"),
        "int clean_unit(void) { return 0; }\n",
    )
    .unwrap();
    fs::write(
        outside_dir.join("outside_gen.c"),
        "int outside_gen(void) { return 0; }\n",
    )
    .unwrap();
    fs::write(real.join("build/CMakeCache.txt"), "").unwrap();
    fs::write(outside_dir.join("link.txt"), "cc main.o libk.a -o app\n").unwrap();

    let contracts = member_contracts();
    let entries = vec![
        CompileEntry {
            directory: real.clone(),
            command: format!(
                "\"{compiler}\" -std=c11 -c \"{}\"",
                real.join("src/host.c").to_string_lossy().replace('\\', "/")
            ),
            file: real.join("src/host.c"),
        },
        CompileEntry {
            directory: real.join("build/sub"),
            command: format!(
                "\"{compiler}\" -std=c11 -c \"{}\"",
                real.join("lib/gen/clean.c")
                    .to_string_lossy()
                    .replace('\\', "/")
            ),
            file: real.join("lib/gen/clean.c"),
        },
    ];

    // 1. `TokensAbsent` generator source escaping `source_root` via `..`.
    let escape_source_scope = Scope {
        evidence_revision: Some("test-rev".into()),
        outside: vec![Outside {
            fragment: "/lib/gen/clean.c".into(),
            why: "escaping generator source".into(),
            evidence: Evidence::TokensAbsent {
                sources: vec!["../outside/outside_gen.c".into()],
                generated: BTreeSet::new(),
            },
        }],
    };
    let prepass = member_prepass::run(&entries, &contracts, &escape_source_scope, Some(&real), 1)
        .expect("pre-pass runs");
    assert_eq!(prepass.section["scope"]["held"].as_u64(), Some(0));
    let dropped = prepass.section["scope"]["dropped"].as_object().unwrap();
    assert_eq!(dropped.len(), 1);
    assert!(
        dropped
            .values()
            .next()
            .unwrap()
            .as_str()
            .unwrap()
            .contains("resolves outside source root"),
        "{dropped:?}"
    );

    // 2. `TokensAbsent` missing/uncanonicalizable generator source.
    let missing_source_scope = Scope {
        evidence_revision: Some("test-rev".into()),
        outside: vec![Outside {
            fragment: "/lib/gen/clean.c".into(),
            why: "missing generator source".into(),
            evidence: Evidence::TokensAbsent {
                sources: vec!["lib/gen/does_not_exist.c".into()],
                generated: BTreeSet::new(),
            },
        }],
    };
    let prepass = member_prepass::run(&entries, &contracts, &missing_source_scope, Some(&real), 1)
        .expect("pre-pass runs");
    assert_eq!(prepass.section["scope"]["held"].as_u64(), Some(0));
    assert_eq!(
        prepass.section["scope"]["dropped"]
            .as_object()
            .unwrap()
            .len(),
        1
    );

    // 3. `NotLinked` link-line path escaping CMake build root via `..`.
    let escape_link_scope = Scope {
        evidence_revision: Some("test-rev".into()),
        outside: vec![Outside {
            fragment: "/lib/gen/clean.c".into(),
            why: "escaping link line".into(),
            evidence: Evidence::NotLinked {
                links: vec!["../../outside/link.txt".into()],
                linked: "libk.a".into(),
                unlinked: "k++".into(),
            },
        }],
    };
    let prepass = member_prepass::run(&entries, &contracts, &escape_link_scope, Some(&real), 1)
        .expect("pre-pass runs");
    assert_eq!(prepass.section["scope"]["held"].as_u64(), Some(0));
    let dropped = prepass.section["scope"]["dropped"].as_object().unwrap();
    assert_eq!(dropped.len(), 1);
    assert!(
        dropped
            .values()
            .next()
            .unwrap()
            .as_str()
            .unwrap()
            .contains("resolves outside CMake build root"),
        "{dropped:?}"
    );

    // 4. (Unix) `TokensAbsent` generator source symlink escaping `source_root`.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            outside_dir.join("outside_gen.c"),
            real.join("lib/gen/escape_link.c"),
        )
        .unwrap();
        let symlink_escape_scope = Scope {
            evidence_revision: Some("test-rev".into()),
            outside: vec![Outside {
                fragment: "/lib/gen/clean.c".into(),
                why: "symlink escaping source root".into(),
                evidence: Evidence::TokensAbsent {
                    sources: vec!["lib/gen/escape_link.c".into()],
                    generated: BTreeSet::new(),
                },
            }],
        };
        let prepass =
            member_prepass::run(&entries, &contracts, &symlink_escape_scope, Some(&real), 1)
                .expect("pre-pass runs");
        assert_eq!(prepass.section["scope"]["held"].as_u64(), Some(0));
        let dropped = prepass.section["scope"]["dropped"].as_object().unwrap();
        assert_eq!(dropped.len(), 1);
        assert!(
            dropped
                .values()
                .next()
                .unwrap()
                .as_str()
                .unwrap()
                .contains("resolves outside source root"),
            "{dropped:?}"
        );
    }
}
