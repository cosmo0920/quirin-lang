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

//! Card **MEMBER-PREPASS-ASSEMBLY-UNITS** (gateway rule 12n, amended in place):
//! C's token-skipping premise does not hold for assembly units (`.S`, `.s`),
//! which write through offsets and symbols no record names (and whose `-E`
//! output for `.s` is empty). Every assembly unit in the program (not excluded
//! with re-verified `not-linked` evidence) must be recorded as unread without
//! scoping and open every invoked callback member, whether or not its `-E`
//! text names a watched token.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::compile_db::CompileEntry;
use qcore_audit::member_prepass::{
    self, Evidence, NonCPrepassAction, Outside, Scope, non_c_prepass_action,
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
            eprintln!("skipping Clang-dependent assembly pre-pass test: {reason}");
            None
        }
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "qcore-member-prepass-asm-{name}-{}-{}",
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

/// Minimal LLP64-safe contracts invoking two distinct callback members:
/// `handle_s.conf.err_cb` and `other_s.cb`.
fn member_contracts() -> ResourceContracts {
    const MODULE: &str = "\
module contract;

extern fn serve_err(rk: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(rk);
    ensures normal resource_callback_member_invoked(rk, handle_s.conf.err_cb, rk);
    ensures normal resource_return_none();
};

extern fn serve_other(o: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(o);
    ensures normal resource_callback_member_invoked(o, other_s.cb, o);
    ensures normal resource_return_none();
};
";
    qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
        "assembly_units.qv".into(),
        MODULE.into(),
    )]))
    .expect("member contracts load")
}

/// LLP64-safe C unit defining both records without storing into either member.
const BASE_C: &str = "\
typedef void log_fn(void *);
struct conf_s { log_fn *log_cb; log_fn *err_cb; int level; };
struct handle_s { int kind; struct conf_s conf; };
struct other_s { log_fn *cb; };
void serve_err(struct handle_s *rk);
void serve_other(struct other_s *o);
void use_err(struct handle_s *h) { serve_err(h); }
void use_other(struct other_s *o) { serve_other(o); }
";

fn build_entry(compiler: &str, dir: &Path, rel: &str, extra_flags: &[&str]) -> CompileEntry {
    let mut cmd = format!("\"{compiler}\"");
    if rel.ends_with(".c") {
        cmd.push_str(" -std=c11");
    } else if rel.ends_with(".cpp") {
        cmd.push_str(" -std=c++17");
    }
    for flag in extra_flags {
        cmd.push(' ');
        cmd.push_str(flag);
    }
    cmd.push_str(&format!(" -c {rel} -o {rel}.o"));
    CompileEntry {
        directory: dir.to_path_buf(),
        command: cmd,
        file: dir.join(rel),
    }
}

#[test]
fn non_c_prepass_action_matches_lean_decision_table() {
    assert_eq!(
        non_c_prepass_action(false, false),
        NonCPrepassAction::UnreadOpenAll
    );
    assert_eq!(
        non_c_prepass_action(false, true),
        NonCPrepassAction::UnreadOpenAll
    );
    assert_eq!(non_c_prepass_action(true, false), NonCPrepassAction::Skip);
    assert_eq!(
        non_c_prepass_action(true, true),
        NonCPrepassAction::UnreadScoped
    );
}

#[test]
fn silent_preprocessed_assembly_dot_cap_s_opens_every_member() {
    let Some(clang) = clang() else { return };
    let compiler = clang.to_str().unwrap().replace('\\', "/");
    let scratch = Scratch::new("silent-cap-s");
    fs::create_dir_all(scratch.path().join("src")).unwrap();
    fs::write(scratch.path().join("src/use.c"), BASE_C).unwrap();
    // Preprocessed assembly (.S) that names NO watched token (like
    // `huf_decompress_amd64.S` or `lj_vm.S`): writes through raw offsets,
    // so C's token-skipping premise does not hold.
    fs::write(
        scratch.path().join("src/fast_decompress.S"),
        "\t.text\n\t.globl fast_decompress\nfast_decompress:\n\tret\n",
    )
    .unwrap();

    let entries = vec![
        build_entry(&compiler, scratch.path(), "src/use.c", &[]),
        build_entry(&compiler, scratch.path(), "src/fast_decompress.S", &[]),
    ];
    let prepass = member_prepass::run(
        &entries,
        &member_contracts(),
        &Scope::default(),
        Some(scratch.path()),
        1,
    )
    .expect("prepass runs");

    let asm_key = prepass
        .facts
        .unread
        .keys()
        .find(|k| k.ends_with("src/fast_decompress.S"))
        .expect("silent .S assembly unit must be recorded as unread");
    assert!(
        prepass.facts.unread[asm_key].contains("a unit that is not C (`S`)"),
        "{:?}",
        prepass.facts.unread
    );
    assert!(
        !prepass.facts.scoped.contains_key(asm_key),
        "assembly unit must never be scoped"
    );
    for member in ["handle_s.conf.err_cb", "other_s.cb"] {
        assert!(
            prepass.facts.closure(member).is_err(),
            "member `{member}` must be open when a silent .S unit is in the program"
        );
        assert!(
            prepass.facts.opening(member).contains_key(asm_key),
            "silent .S unit must appear in opening(`{member}`)"
        );
    }
}

#[test]
fn raw_assembly_dot_lower_s_with_empty_preprocess_opens_every_member() {
    let Some(clang) = clang() else { return };
    let compiler = clang.to_str().unwrap().replace('\\', "/");
    let scratch = Scratch::new("raw-lower-s");
    fs::create_dir_all(scratch.path().join("src")).unwrap();
    fs::write(scratch.path().join("src/use.c"), BASE_C).unwrap();
    // Raw assembly (.s) whose `-E` output is empty (like WAMR's
    // `invokeNative_em64.s`): it can never name a watched token via `-E`,
    // yet must still fail closed and open every member.
    fs::write(
        scratch.path().join("src/invoke_native.s"),
        "\t.text\n\t.globl invoke_native_stub\ninvoke_native_stub:\n\tret\n",
    )
    .unwrap();

    let entries = vec![
        build_entry(&compiler, scratch.path(), "src/use.c", &[]),
        build_entry(&compiler, scratch.path(), "src/invoke_native.s", &[]),
    ];
    let prepass = member_prepass::run(
        &entries,
        &member_contracts(),
        &Scope::default(),
        Some(scratch.path()),
        1,
    )
    .expect("prepass runs");

    let asm_key = prepass
        .facts
        .unread
        .keys()
        .find(|k| k.ends_with("src/invoke_native.s"))
        .expect("raw .s assembly unit must be recorded as unread");
    assert!(
        !prepass.facts.scoped.contains_key(asm_key),
        "raw .s assembly unit must never be scoped"
    );
    for member in ["handle_s.conf.err_cb", "other_s.cb"] {
        assert!(
            prepass.facts.closure(member).is_err(),
            "member `{member}` must be open when a .s unit is in the program"
        );
        assert!(
            prepass.facts.opening(member).contains_key(asm_key),
            "raw .s unit must appear in opening(`{member}`)"
        );
    }
}

#[test]
fn assembly_unit_naming_a_watched_token_opens_every_member() {
    let Some(clang) = clang() else { return };
    let compiler = clang.to_str().unwrap().replace('\\', "/");
    let scratch = Scratch::new("naming-cap-s");
    fs::create_dir_all(scratch.path().join("src")).unwrap();
    fs::write(scratch.path().join("src/use.c"), BASE_C).unwrap();
    fs::write(
        scratch.path().join("src/vm.S"),
        "\t.text\n\t.globl other_s\nother_s:\n\tret\n",
    )
    .unwrap();

    let entries = vec![
        build_entry(&compiler, scratch.path(), "src/use.c", &[]),
        build_entry(&compiler, scratch.path(), "src/vm.S", &[]),
    ];
    let prepass = member_prepass::run(
        &entries,
        &member_contracts(),
        &Scope::default(),
        Some(scratch.path()),
        1,
    )
    .expect("prepass runs");

    let asm_key = prepass
        .facts
        .unread
        .keys()
        .find(|k| k.ends_with("src/vm.S"))
        .expect(".S assembly unit naming a token must be recorded as unread");
    assert!(
        !prepass.facts.scoped.contains_key(asm_key),
        "assembly unit naming a token must not be scoped"
    );
    for member in ["handle_s.conf.err_cb", "other_s.cb"] {
        assert!(
            prepass.facts.closure(member).is_err(),
            "member `{member}` must be open"
        );
        assert!(prepass.facts.opening(member).contains_key(asm_key));
    }
}

#[test]
fn whole_text_cxx_naming_no_token_is_skipped_and_closes_members() {
    let Some(clang) = clang() else { return };
    let compiler = clang.to_str().unwrap().replace('\\', "/");
    let scratch = Scratch::new("silent-cxx");
    fs::create_dir_all(scratch.path().join("src")).unwrap();
    fs::write(scratch.path().join("src/use.c"), BASE_C).unwrap();
    fs::write(
        scratch.path().join("src/silent.cpp"),
        "int silent_helper(int x) { return x + 1; }\n",
    )
    .unwrap();

    let entries = vec![
        build_entry(&compiler, scratch.path(), "src/use.c", &[]),
        build_entry(&compiler, scratch.path(), "src/silent.cpp", &[]),
    ];
    let prepass = member_prepass::run(
        &entries,
        &member_contracts(),
        &Scope::default(),
        Some(scratch.path()),
        1,
    )
    .expect("prepass runs");

    assert!(
        prepass.facts.unread.is_empty(),
        "whole-text C++ unit naming no watched token should be skipped: {:?}",
        prepass.facts.unread
    );
    for member in ["handle_s.conf.err_cb", "other_s.cb"] {
        assert!(
            matches!(prepass.facts.closure(member), Ok(ref set) if set.is_empty()),
            "member `{member}` should close empty"
        );
    }
}

#[test]
fn not_linked_scope_exclusion_holds_for_unlinked_assembly_and_fails_closed_when_linked() {
    let Some(clang) = clang() else { return };
    let compiler = clang.to_str().unwrap().replace('\\', "/");
    let scratch = Scratch::new("not-linked-asm");
    fs::create_dir_all(scratch.path().join("src")).unwrap();
    fs::create_dir_all(scratch.path().join("build/bin")).unwrap();
    fs::write(scratch.path().join("build/CMakeCache.txt"), "").unwrap();
    fs::write(scratch.path().join("src/use.c"), BASE_C).unwrap();
    fs::write(
        scratch.path().join("src/unused_asm.S"),
        "\t.text\n\t.globl unused_asm_fn\nunused_asm_fn:\n\tret\n",
    )
    .unwrap();

    let scope = Scope {
        evidence_revision: Some("test-rev".into()),
        outside: vec![Outside {
            fragment: "/src/unused_asm.S".into(),
            why: "assembly target not linked into audited binary".into(),
            evidence: Evidence::NotLinked {
                links: vec!["bin/link.txt".into()],
                linked: "libcore.a".into(),
                unlinked: "libunused_asm.a".into(),
            },
        }],
    };
    let entries = vec![
        build_entry(&compiler, scratch.path(), "src/use.c", &[]),
        CompileEntry {
            directory: scratch.path().join("build"),
            command: format!("\"{compiler}\" -c ../src/unused_asm.S -o unused_asm.S.o"),
            file: scratch.path().join("src/unused_asm.S"),
        },
    ];

    // Held: link line links `libcore.a` and does not link `libunused_asm.a`.
    fs::write(
        scratch.path().join("build/bin/link.txt"),
        "cc main.o libcore.a -o app\n",
    )
    .unwrap();
    let held = member_prepass::run(
        &entries,
        &member_contracts(),
        &scope,
        Some(scratch.path()),
        1,
    )
    .expect("prepass runs");
    assert!(held.facts.unread.is_empty(), "{:?}", held.facts.unread);
    assert!(matches!(
        held.facts.closure("handle_s.conf.err_cb"),
        Ok(ref set) if set.is_empty()
    ));

    // Dropped: link line now links `libunused_asm.a`; exclusion is dropped
    // and the silent assembly unit immediately opens every member fail-closed.
    fs::write(
        scratch.path().join("build/bin/link.txt"),
        "cc main.o libcore.a libunused_asm.a -o app\n",
    )
    .unwrap();
    let dropped = member_prepass::run(
        &entries,
        &member_contracts(),
        &scope,
        Some(scratch.path()),
        1,
    )
    .expect("prepass runs");
    assert!(
        dropped
            .facts
            .unread
            .keys()
            .any(|k| k.ends_with("src/unused_asm.S")),
        "dropped assembly exclusion must become unread: {:?}",
        dropped.facts.unread
    );
    for member in ["handle_s.conf.err_cb", "other_s.cb"] {
        assert!(
            dropped.facts.closure(member).is_err(),
            "member `{member}` must be open once assembly exclusion drops"
        );
    }
}
