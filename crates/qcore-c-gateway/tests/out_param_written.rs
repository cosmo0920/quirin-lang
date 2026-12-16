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

//! Card OUT-PARAM-UNCONDITIONAL-WRITERS: `resource_written(p)` (contract
//! specification §C04.2) on the source review's initialization check.
//!
//! A row reads Safe only when its custody leaf is Safe and the source review
//! publishes no observation for it; a published `UninitializedCallArgument`
//! row is the Unknown the audit prints as `source review Unknown`. The
//! fixture declarations mirror the shipped ones (`lua_tolstring`'s `len`,
//! `flb_input_chunk_get_tag`'s two slots). The same rows are also read under
//! the same declarations with every `resource_written` clause removed, the
//! card's base reading, so the suite shows that the clause alone moves them.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::function_linker::{ExternalLinkPremise, link_audit};
use qcore_c_gateway::index_extent::source_observations::ObservationKind;
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::verdict::Verdict;

const CONTRACTS: &str = "module contract;

extern fn w_tolstring(L: ptr<mut, u8>, idx: i32, len: ptr<mut, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(L);
    ensures normal resource_borrowed(idx);
    ensures normal resource_borrowed(len);
    ensures normal resource_written(len);
    ensures normal resource_return_interior(L, nullable);
};

extern fn w_get_tag(ic: ptr<mut, u8>,
                    tag_buf: ptr<mut, ptr<const, u8>>,
                    tag_len: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ic);
    ensures normal resource_borrowed(tag_buf);
    ensures normal resource_borrowed(tag_len);
    ensures normal resource_out_derived(tag_buf, ic, nullable);
    ensures normal resource_written(tag_buf);
    ensures normal resource_written(tag_len);
    ensures normal resource_return_none();
};

extern fn w_fill_maybe(out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out);
    ensures normal resource_return_none();
};

extern fn w_sink_n(s: ptr<const, u8>, n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn w_sink_i(v: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};
";

const SOURCE: &str = r#"
typedef struct lua_State lua_State;
typedef const char *(*w_reader)(lua_State *, int, __SIZE_TYPE__ *);
const char *w_tolstring(lua_State *L, int idx, __SIZE_TYPE__ *len);
int w_get_tag(void *ic, const char **tag_buf, int *tag_len);
int w_fill_maybe(int *out);
void w_sink_n(const char *s, __SIZE_TYPE__ n);
void w_sink_i(int v);

/* Positive controls: a declared unconditional write through `&NAME`. */
void written_len(lua_State *L) {
    __SIZE_TYPE__ len;
    const char *s = w_tolstring(L, 1, &len);
    w_sink_n(s, len);
}
void written_two_slots(void *ic) {
    const char *tag;
    int tag_len;
    w_get_tag(ic, &tag, &tag_len);
    w_sink_n(tag, (__SIZE_TYPE__) tag_len);
}
void written_parenthesized(lua_State *L) {
    __SIZE_TYPE__ len;
    w_tolstring(L, 1, (&len));
    w_sink_n("x", len);
}
void written_on_both_branches(lua_State *L, int c) {
    __SIZE_TYPE__ len;
    if (c) {
        w_tolstring(L, 1, &len);
    } else {
        w_tolstring(L, 2, &len);
    }
    w_sink_n("x", len);
}

/* Negative controls: each keeps the observation. */
void no_writer_call(void) {
    __SIZE_TYPE__ len;
    w_sink_n("x", len);
}
void borrowed_only(void) {
    int v;
    w_fill_maybe(&v);
    w_sink_i(v);
}
void cast_callee(lua_State *L) {
    __SIZE_TYPE__ len;
    ((w_reader) w_tolstring)(L, 1, &len);
    w_sink_n("x", len);
}
void indirect_callee(lua_State *L, w_reader reader) {
    __SIZE_TYPE__ len;
    reader(L, 1, &len);
    w_sink_n("x", len);
}
void cast_address(lua_State *L) {
    unsigned int half;
    w_tolstring(L, 1, (__SIZE_TYPE__ *) &half);
    w_sink_i((int) half);
}
void use_before_write(lua_State *L) {
    __SIZE_TYPE__ len;
    w_sink_n("x", len);
    w_tolstring(L, 1, &len);
}
void written_on_one_branch(lua_State *L, int c) {
    __SIZE_TYPE__ len;
    if (c) {
        w_tolstring(L, 1, &len);
    }
    w_sink_n("x", len);
}
"#;

const POSITIVE: [&str; 4] = [
    "written_len",
    "written_two_slots",
    "written_parenthesized",
    "written_on_both_branches",
];

const NEGATIVE: [&str; 7] = [
    "no_writer_call",
    "borrowed_only",
    "cast_callee",
    "indirect_callee",
    "cast_address",
    "use_before_write",
    "written_on_one_branch",
];

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-out-param-written-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent out-parameter written test: {reason}");
            false
        }
    }
}

/// The declarations without any `resource_written` clause: the base reading.
fn base_contracts() -> String {
    CONTRACTS
        .lines()
        .filter(|line| !line.contains("resource_written"))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// `(row verdict, observation keys)` of every function, through the
/// function-linker route the audit publishes.
fn rows(contracts_text: &str) -> BTreeMap<String, (&'static str, Vec<String>)> {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "out_param_written.qv".to_owned(),
        contracts_text.to_owned(),
    )]))
    .expect("the fixture contracts load");
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source: SOURCE,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "written.c",
        "options",
        &contracts,
    )
    .expect("the fixture extracts");
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let report = link_audit(
        &store,
        std::slice::from_ref(&manifest),
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();
    report.units[0]
        .functions
        .iter()
        .map(|(name, leaf)| {
            let keys: Vec<String> = leaf
                .source_observations
                .iter()
                .map(|row| format!("{:?}: {}", row.kind, row.message))
                .collect();
            let verdict = match (leaf.verdict, keys.is_empty()) {
                (Verdict::Safe, true) => "Safe",
                (Verdict::Unsafe, _) => "Unsafe",
                (Verdict::Pending, true) => "Pending",
                _ => "Unknown",
            };
            (name.clone(), (verdict, keys))
        })
        .collect()
}

/// Every positive row is Safe under the declarations, and Unknown on an
/// initialization observation without the clause.
#[test]
fn a_declared_unconditional_write_initializes_the_addressed_local() {
    if !clang_available() {
        return;
    }
    let tip = rows(CONTRACTS);
    let base = rows(&base_contracts());
    for name in POSITIVE {
        let (verdict, keys) = &tip[name];
        assert_eq!(*verdict, "Safe", "{name}: {keys:?}");
        let (verdict, keys) = &base[name];
        assert_eq!(*verdict, "Unknown", "{name} at base: {keys:?}");
        assert!(
            keys.iter()
                .all(|key| key.starts_with("UninitializedCallArgument: ")),
            "{name} at base: {keys:?}"
        );
    }
}

/// No writer call, a borrow-only callee, a cast or indirect callee, a cast
/// address, a use before the call and a write on one branch keep the
/// observation, with and without the clause.
#[test]
fn every_other_shape_keeps_the_initialization_observation() {
    if !clang_available() {
        return;
    }
    let tip = rows(CONTRACTS);
    let base = rows(&base_contracts());
    for name in NEGATIVE {
        for (side, rows) in [("tip", &tip), ("base", &base)] {
            let (verdict, keys) = &rows[name];
            assert_eq!(*verdict, "Unknown", "{name} ({side}): {keys:?}");
            assert!(
                keys.iter().any(|key| key.starts_with(&format!(
                    "{:?}: ",
                    ObservationKind::UninitializedCallArgument
                ))),
                "{name} ({side}): {keys:?}"
            );
        }
    }
    assert_eq!(tip.len(), POSITIVE.len() + NEGATIVE.len());
}

/// The loader admits the clause only where it means what it says.
#[test]
fn the_loader_refuses_every_misplaced_written_clause() {
    let declaration = |params: &str, clauses: &str| {
        format!(
            "module contract;\nextern fn w_bad({params}) -> i32\ncontract {{\n    requires resource_contract_v1;\n{clauses}}};\n"
        )
    };
    let load = |text: String| {
        load_resource_contract_sources(&BTreeMap::from([("bad.qv".to_owned(), text)]))
    };
    for (what, text) in [
        (
            "an immutable pointer",
            declaration(
                "p: ptr<const, u8>",
                "    ensures normal resource_borrowed(p);\n    ensures normal resource_written(p);\n    ensures normal resource_return_none();\n",
            ),
        ),
        (
            "a scalar",
            declaration(
                "p: i32",
                "    ensures normal resource_borrowed(p);\n    ensures normal resource_written(p);\n    ensures normal resource_return_none();\n",
            ),
        ),
        (
            "a duplicate",
            declaration(
                "p: ptr<mut, u8>",
                "    ensures normal resource_borrowed(p);\n    ensures normal resource_written(p);\n    ensures normal resource_written(p);\n    ensures normal resource_return_none();\n",
            ),
        ),
        (
            "an unknown parameter",
            declaration(
                "p: ptr<mut, u8>",
                "    ensures normal resource_borrowed(p);\n    ensures normal resource_written(q);\n    ensures normal resource_return_none();\n",
            ),
        ),
        (
            "an out slot",
            declaration(
                "p: ptr<mut, ptr<mut, u8>>",
                "    ensures normal resource_out(p, nullable);\n    ensures normal resource_written(p);\n    ensures normal resource_return_none();\n",
            ),
        ),
        (
            "a return-code class",
            declaration(
                "p: ptr<mut, u8>",
                "    ensures normal resource_borrowed(p);\n    ensures normal resource_written(p);\n    ensures normal resource_on_return(eq, 0, resource_return_none());\n    ensures normal resource_on_return(ne, 0, resource_return_none());\n",
            ),
        ),
        (
            "a non-local exit",
            declaration(
                "p: ptr<mut, u8>",
                "    ensures normal resource_borrowed(p);\n    ensures normal resource_written(p);\n    ensures normal resource_return_none();\n    ensures normal resource_non_local_exit();\n",
            ),
        ),
    ] {
        assert!(load(text.clone()).is_err(), "{what} admitted:\n{text}");
    }
    let good = declaration(
        "p: ptr<mut, u8>",
        "    ensures normal resource_borrowed(p);\n    ensures normal resource_written(p);\n    ensures normal resource_return_none();\n",
    );
    let contracts = load(good).expect("a plain written position loads");
    let contract = &contracts.functions()["w_bad"];
    assert!(contract.writes_on_every_return(0));
    // Custody reads the position as a borrow: the projection drops the clause.
    assert!(contract.custody_projection().written.is_empty());
}

/// The fixture rows' verdicts, pinned by
/// `locks/out_param_written.verdicts.lock` (the declarations' reading).
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("out_param_written.qv", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("out_param_written");
    for (name, (verdict, keys)) in rows(CONTRACTS) {
        session.record(
            name.clone(),
            name,
            "out_param_written",
            &contracts_sha,
            SOURCE,
            verdict,
            keys,
        );
    }
    assert_eq!(session.len(), 11);
    session.verify_or_emit(include_str!("locks/out_param_written.verdicts.lock"));
}
