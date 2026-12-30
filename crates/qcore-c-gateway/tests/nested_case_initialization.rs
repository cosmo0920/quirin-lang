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

//! Card **SOURCE-REVIEW-NESTED-CASE-INITIALIZATION**: `case` and `default`
//! labels nested inside `if`, loops (`while`/`for`/`do`), or inner compound
//! statements of a `switch` body must join the enclosing `switch`'s entry
//! state, without crossing into a nested inner `switch`.

#[path = "support/clang_gap.rs"]
mod clang_gap;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::index_extent::source_observations::{ObservationKind, SourceObservation};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::verdict::Verdict;

static SEQ: AtomicUsize = AtomicUsize::new(0);

fn temp_store_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qcore-nested-case-init-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp store dir");
    dir
}

fn observe_unit(source: &str) -> BTreeMap<String, Vec<SourceObservation>> {
    let dir = temp_store_dir();
    let store = BinaryFragmentStore::new(&dir, MAX_OBJECT_BYTES).expect("fragment store");
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "nested_case_init.c",
        "options",
        &ResourceContracts::default(),
    )
    .expect("extract prepared unit");
    let manifest = store.read_manifest(&receipt.manifest_id).expect("manifest");
    let _ = fs::remove_dir_all(&dir);
    let observed = manifest
        .functions
        .into_iter()
        .map(|leaf| (leaf.function, leaf.source_observations))
        .collect::<BTreeMap<_, _>>();
    // An absent observation is no clearance, so no case here is `Safe`.
    for (function, observations) in &observed {
        verdict_lock::record_running_case(
            &format!("// function: {function}\n{source}"),
            "Unknown",
            observations
                .iter()
                .map(|one| {
                    format!(
                        "{:?} {:?} {}: {}",
                        one.status, one.kind, one.site, one.message
                    )
                })
                .collect(),
        );
    }
    observed
}

#[test]
fn nested_switch_labels_join_enclosing_switch_entry_state() {
    if !clang_available() {
        return;
    }
    let source = r#"
int c(void);
void sink(void *x);
void sink_int(int x);

void nested_case_in_if(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (c()) {
    case 1:
            sink(k);
        }
        break;
    }
}

void nested_case_in_if_after_break(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        break;
    if (c()) {
    case 1:
        sink(k);
    }
    break;
    }
}

void nested_case_in_if_zero(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (0) {
    case 1:
            sink(k);
        }
        break;
    }
}

void nested_case_in_else(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (c()) {
            ;
        } else {
    case 1:
            sink(k);
        }
        break;
    }
}

void nested_case_in_compound(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        {
    case 1:
            sink(k);
        }
        break;
    }
}

void nested_case_in_while(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        while (c()) {
    case 1:
            sink(k);
            break;
        }
        break;
    }
}

void nested_case_in_while_after_break(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        break;
    while (c()) {
    case 1:
        sink(k);
        break;
    }
    }
}

void nested_case_in_while_duffs_uninit(int n) {
    void *k;
    switch (n) {
    case 0:
        break;
    while (c()) {
        sink(k);
    case 1:
        ;
    }
    }
}

void nested_case_in_while_duffs_init(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        break;
    while (c()) {
        sink(k);
    case 1:
        k = p;
    }
    }
}

void nested_case_in_for(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        for (int i = 0; i < 4; i++) {
    case 1:
            sink(k);
            break;
        }
        break;
    }
}

void nested_case_in_for_skips_init(int n) {
    int i;
    switch (n) {
    case 0:
        for (i = 0; i < 4; i++) {
    case 1:
            sink_int(i);
            break;
        }
        break;
    }
}

void nested_default_in_if_uninit(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (c()) {
    default:
            sink(k);
        }
        break;
    }
}

void nested_default_in_if_init(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        break;
    if (c()) {
    default:
        k = p;
        break;
    }
    }
    sink(k);
}

void nested_case_initialized_before_use(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (c()) {
    case 1:
            k = p;
            sink(k);
        }
        break;
    }
}

void inner_switch_does_not_inherit_outer_incoming(int n, int m, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        switch (m) {
        case 1:
            sink(k);
            break;
        }
        break;
    }
}

void inner_switch_default_does_not_satisfy_outer_switch(int n, int m, void *p) {
    void *k;
    switch (n) {
    case 0:
        switch (m) {
        default:
            k = p;
            break;
        }
        break;
    }
    sink(k);
}
"#;
    let obs = observe_unit(source);
    let has_uninit = |fn_name: &str| {
        obs.get(fn_name).is_some_and(|items| {
            items.iter().any(|o| {
                o.kind == ObservationKind::UninitializedCallArgument && o.status == Verdict::Unknown
            })
        })
    };
    for must_flag in [
        "nested_case_in_if",
        "nested_case_in_if_after_break",
        "nested_case_in_if_zero",
        "nested_case_in_else",
        "nested_case_in_compound",
        "nested_case_in_while",
        "nested_case_in_while_after_break",
        "nested_case_in_while_duffs_uninit",
        "nested_case_in_for",
        "nested_case_in_for_skips_init",
        "nested_default_in_if_uninit",
        "inner_switch_default_does_not_satisfy_outer_switch",
    ] {
        assert!(
            has_uninit(must_flag),
            "expected UninitializedCallArgument (Unknown) for {must_flag}, got: {:?}",
            obs.get(must_flag)
        );
    }
    for must_be_clean in [
        "nested_case_in_while_duffs_init",
        "nested_default_in_if_init",
        "nested_case_initialized_before_use",
        "inner_switch_does_not_inherit_outer_incoming",
    ] {
        assert!(
            obs.get(must_be_clean).is_some_and(|items| items.is_empty()),
            "expected clean observations for {must_be_clean}, got: {:?}",
            obs.get(must_be_clean)
        );
    }
}

/// Every case above, replayed and pinned by `locks/nested_case_initialization.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "nested_case_initialization",
        "nested_case_init.c",
        "none",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[(
            "nested_switch_labels_join_enclosing_switch_entry_state",
            nested_switch_labels_join_enclosing_switch_entry_state as fn(),
        )],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/nested_case_initialization.verdicts.lock"
    ));
}
