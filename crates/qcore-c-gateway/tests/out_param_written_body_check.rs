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

//! Card OUT-PARAM-WRITTEN-BODY-CHECK: in a defining translation unit, each
//! declared `resource_written(p)` clause is checked against the function's own
//! body and withdrawn fail-closed unless every normal return path stores
//! through `p` (directly, via full-object `memset`/`memcpy`, or through
//! another confirmed/standing written position). In a non-defining unit, the
//! external declaration stands.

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

extern fn w_ext(out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_every_path(c: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_nonnull_self(out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_deleg_confirmed(c: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_deleg_external(out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_memset_full(out: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_goto_suffix(n: i32, out: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_early_return(c: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_one_branch(c: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_other_guard(other: ptr<mut, u8>, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(other);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_goto_skip(c: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_deleg_withdrawn(c: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_mut_a(c: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_mut_b(c: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();
};

extern fn w_partial_two(c: i32, a: ptr<mut, u8>, b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_written(a);
    ensures normal resource_written(b);
    ensures normal resource_return_none();
};

extern fn sink_sz(n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn memset(dst: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_interior(dst, nonnull);
};
";

const SOURCE: &str = r#"
void *memset(void *dst, int c, __SIZE_TYPE__ n);
void sink_sz(__SIZE_TYPE__ n);

/* External (non-defining unit): declaration stands. */
int w_ext(__SIZE_TYPE__ *out);

/* Forward declaration for reverse-order delegation test. */
int w_every_path(int c, __SIZE_TYPE__ *out);
int w_mut_b(int c, __SIZE_TYPE__ *out);

/* Positive defining-unit writers: every normal return path stores through out. */
int w_deleg_confirmed(int c, __SIZE_TYPE__ *out) {
    return w_every_path(c, out);
}

int w_every_path(int c, __SIZE_TYPE__ *out) {
    if (c) {
        *out = 1;
        return -1;
    }
    *out = 2;
    return 0;
}

int w_nonnull_self(__SIZE_TYPE__ *out) {
    if (out != (void *)0) {
        *out = 7;
    }
    return 0;
}

int w_deleg_external(__SIZE_TYPE__ *out) {
    return w_ext(out);
}

void w_memset_full(__SIZE_TYPE__ *out) {
    memset(out, 0, sizeof(*out));
}

void w_goto_suffix(int n, __SIZE_TYPE__ *out) {
    __SIZE_TYPE__ acc = 0;
    for (int i = 0; i < n; i++) {
        if (i == 1) {
            goto next;
        }
        acc += 1;
    next:
        acc += 2;
    }
    *out = acc;
}

/* Negative defining-unit writers: at least one return path may skip writing *out. */
int w_early_return(int c, __SIZE_TYPE__ *out) {
    if (c) {
        return -1;
    }
    *out = 3;
    return 0;
}

int w_one_branch(int c, __SIZE_TYPE__ *out) {
    if (c) {
        *out = 4;
    }
    return 0;
}

int w_other_guard(int *other, __SIZE_TYPE__ *out) {
    if (other != (void *)0) {
        *out = 5;
    }
    return 0;
}

int w_goto_skip(int c, __SIZE_TYPE__ *out) {
    if (c) {
        goto done;
    }
    *out = 6;
done:
    return 0;
}

int w_deleg_withdrawn(int c, __SIZE_TYPE__ *out) {
    return w_early_return(c, out);
}

int w_mut_a(int c, __SIZE_TYPE__ *out) {
    if (c) {
        return 0;
    }
    return w_mut_b(c, out);
}

int w_mut_b(int c, __SIZE_TYPE__ *out) {
    if (c) {
        return 0;
    }
    return w_mut_a(c, out);
}

/* Partial: writes `a` on every return path, skips `b` on early return. */
int w_partial_two(int c, __SIZE_TYPE__ *a, __SIZE_TYPE__ *b) {
    *a = 10;
    if (c) {
        return -1;
    }
    *b = 20;
    return 0;
}

/* Positive callers: must read Safe with zero observations. */
void caller_external(void) {
    __SIZE_TYPE__ v;
    w_ext(&v);
    sink_sz(v);
}

void caller_every_path(int c) {
    __SIZE_TYPE__ v;
    w_every_path(c, &v);
    sink_sz(v);
}

void caller_nonnull_self(void) {
    __SIZE_TYPE__ v;
    w_nonnull_self(&v);
    sink_sz(v);
}

void caller_deleg_confirmed(int c) {
    __SIZE_TYPE__ v;
    w_deleg_confirmed(c, &v);
    sink_sz(v);
}

void caller_deleg_external(void) {
    __SIZE_TYPE__ v;
    w_deleg_external(&v);
    sink_sz(v);
}

void caller_memset_full(void) {
    __SIZE_TYPE__ v;
    w_memset_full(&v);
    sink_sz(v);
}

void caller_goto_suffix(int n) {
    __SIZE_TYPE__ v;
    w_goto_suffix(n, &v);
    sink_sz(v);
}

void caller_partial_admitted_slot(int c) {
    __SIZE_TYPE__ a;
    __SIZE_TYPE__ b = 0;
    w_partial_two(c, &a, &b);
    sink_sz(a);
}

/* Negative callers: withdrawn clause -> must stay Unknown with UninitializedCallArgument. */
void caller_early_return(int c) {
    __SIZE_TYPE__ v;
    w_early_return(c, &v);
    sink_sz(v);
}

void caller_one_branch(int c) {
    __SIZE_TYPE__ v;
    w_one_branch(c, &v);
    sink_sz(v);
}

void caller_other_guard(int *other) {
    __SIZE_TYPE__ v;
    w_other_guard(other, &v);
    sink_sz(v);
}

void caller_goto_skip(int c) {
    __SIZE_TYPE__ v;
    w_goto_skip(c, &v);
    sink_sz(v);
}

void caller_deleg_withdrawn(int c) {
    __SIZE_TYPE__ v;
    w_deleg_withdrawn(c, &v);
    sink_sz(v);
}

void caller_mutual_recursion(int c) {
    __SIZE_TYPE__ v;
    w_mut_a(c, &v);
    sink_sz(v);
}

void caller_partial_withdrawn_slot(int c) {
    __SIZE_TYPE__ a;
    __SIZE_TYPE__ b;
    w_partial_two(c, &a, &b);
    sink_sz(b);
}
"#;

const POSITIVE_CALLERS: [&str; 8] = [
    "caller_external",
    "caller_every_path",
    "caller_nonnull_self",
    "caller_deleg_confirmed",
    "caller_deleg_external",
    "caller_memset_full",
    "caller_goto_suffix",
    "caller_partial_admitted_slot",
];

const NEGATIVE_CALLERS: [&str; 7] = [
    "caller_early_return",
    "caller_one_branch",
    "caller_other_guard",
    "caller_goto_skip",
    "caller_deleg_withdrawn",
    "caller_mutual_recursion",
    "caller_partial_withdrawn_slot",
];

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-out-param-written-body-check-{}-{}",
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
            eprintln!("skipping Clang-dependent out-parameter written body-check test: {reason}");
            false
        }
    }
}

#[test]
fn defining_unit_checks_resource_written_against_body_and_withdraws_fail_closed() {
    if !clang_available() {
        return;
    }
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "out_param_written_body_check.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("fixture contracts load");
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source: SOURCE,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "written_body_check.c",
        "options",
        &contracts,
    )
    .expect("fixture extracts");
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let report = link_audit(
        &store,
        std::slice::from_ref(&manifest),
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .expect("fixture links");

    let rows: BTreeMap<String, (Verdict, Vec<ObservationKind>)> = report.units[0]
        .functions
        .iter()
        .map(|(name, leaf)| {
            let kinds: Vec<ObservationKind> = leaf
                .source_observations
                .iter()
                .map(|obs| obs.kind.clone())
                .collect();
            let verdict = if leaf.verdict == Verdict::Safe && !kinds.is_empty() {
                Verdict::Unknown
            } else {
                leaf.verdict
            };
            (name.clone(), (verdict, kinds))
        })
        .collect();

    for (name, (verdict, kinds)) in &rows {
        verdict_lock::record_running_case(
            &format!("// function: {name}\n{SOURCE}"),
            &format!("{verdict:?}"),
            kinds.iter().map(|kind| format!("{kind:?}")).collect(),
        );
    }

    for name in POSITIVE_CALLERS {
        let (verdict, kinds) = rows
            .get(name)
            .unwrap_or_else(|| panic!("missing positive caller `{name}`"));
        assert_eq!(
            *verdict,
            Verdict::Safe,
            "expected positive caller `{name}` to be Safe, got {verdict:?} with {kinds:?}"
        );
        assert!(
            kinds.is_empty(),
            "expected positive caller `{name}` to have no source observations, got {kinds:?}"
        );
    }

    for name in NEGATIVE_CALLERS {
        let (verdict, kinds) = rows
            .get(name)
            .unwrap_or_else(|| panic!("missing negative caller `{name}`"));
        assert_eq!(
            *verdict,
            Verdict::Unknown,
            "expected negative caller `{name}` to stay Unknown after withdrawal, got {verdict:?}"
        );
        assert!(
            kinds.contains(&ObservationKind::UninitializedCallArgument),
            "expected negative caller `{name}` to retain UninitializedCallArgument, got {kinds:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/out_param_written_body_check.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "out_param_written_body_check",
        "each function",
        "out_param_written_body_check",
        &verdict_lock::canonical_contracts_sha256(&[(
            "out_param_written_body_check.qv",
            CONTRACTS,
        )]),
        &[(
            "defining_unit_checks_resource_written_against_body_and_withdraws_fail_closed",
            defining_unit_checks_resource_written_against_body_and_withdraws_fail_closed as fn(),
        )],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/out_param_written_body_check.verdicts.lock"
    ));
}
