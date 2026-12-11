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

//! Tests for:
//! 1. Declared `quant live` member-release body admissibility (`legacy_member_effect.rs`):
//!    a `Borrowed`-formal reset body whose kept-formal member releases are all
//!    covered by unguarded `quant live #P: T.path |-> #released|#stale;` clauses
//!    certifies `Safe`, while uncovered or `Stale`-vs-`#released` bodies fail closed.
//! 2. Nested pure data calls inside pure `resource_callback_registry_invoked`
//!    calls (`legacy_nested_call.rs`): e.g. `msgpack_pack_double(pck, strtod(p, NULL))`
//!    certifies `Safe` when `pck` is an admitted registry holder, and fails closed
//!    when `pck` is not.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

fn contracts(source: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([("test.qv".to_owned(), source.to_owned())]))
        .expect("contracts load")
}

fn status_of(c_source: &str, name: &str, loaded: &ResourceContracts) -> (AnalysisStatus, String) {
    let unit = C11TranslationUnit {
        source: c_source,
        ..Default::default()
    };
    match analyze_unrestricted_c11(&unit, name, loaded).expect("analysis") {
        UnrestrictedLegacyResult::Safe(cert) => {
            let s = &cert.summary.functions[name];
            (s.status, format!("{:?}", s.diagnostics))
        }
        UnrestrictedLegacyResult::Unsafe(summary) => {
            let s = &summary.functions[name];
            (s.status, format!("{:?}", s.diagnostics))
        }
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => {
            let s = &summary.functions[name];
            (s.status, format!("{:?}", s.diagnostics))
        }
        UnrestrictedLegacyResult::Unknown {
            partial: None,
            reason,
            ..
        } => (AnalysisStatus::Unknown, format!("{reason:?}")),
    }
}

#[test]
fn declared_quant_live_member_releases_admit_reset_body_and_refuse_uncovered() {
    let base_contracts = r#"
module contract;

extern fn my_free(ptr: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ptr, nullable);
    ensures normal resource_return_none();
};
"#;

    let c_cleared = r#"
#define NULL ((void *)0)
struct pack_state {
    void *tokens;
    void *buf_data;
    int tokens_size;
};
extern void my_free(void *ptr);

void pack_state_reset(struct pack_state *s) {
    my_free(s->tokens);
    s->tokens = NULL;
    s->tokens_size = 0;
    my_free(s->buf_data);
    s->buf_data = NULL;
}
"#;

    // Positive: both released & cleared members are declared `#released`.
    let covered = contracts(&format!(
        "{base_contracts}
extern fn pack_state_reset(s: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    quant live #s: pack_state.tokens |-> #released;
    quant live #s: pack_state.buf_data |-> #released;
}};
"
    ));
    let (st, diag) = status_of(c_cleared, "pack_state_reset", &covered);
    assert_eq!(st, AnalysisStatus::Safe, "covered reset: {diag}");

    // Negative 1: missing `buf_data` in declared `quant live` must fail closed.
    let partial = contracts(&format!(
        "{base_contracts}
extern fn pack_state_reset(s: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    quant live #s: pack_state.tokens |-> #released;
}};
"
    ));
    let (st, diag) = status_of(c_cleared, "pack_state_reset", &partial);
    assert_eq!(st, AnalysisStatus::Unknown, "partial reset: {diag}");

    // Negative 2: releasing WITHOUT clearing (`Stale`) when declared `#released`
    // must fail closed.
    let c_stale = r#"
struct pack_state {
    void *tokens;
    void *buf_data;
};
extern void my_free(void *ptr);

void pack_state_reset(struct pack_state *s) {
    my_free(s->tokens);
    my_free(s->buf_data);
}
"#;
    let (st, diag) = status_of(c_stale, "pack_state_reset", &covered);
    assert_eq!(st, AnalysisStatus::Unknown, "stale reset: {diag}");
}

#[test]
fn nested_pure_data_call_inside_pure_registry_invocation_certifies_and_fails_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let contract_src = r#"
module contract;

extern fn my_strtod(s: ptr<const, u8>, endp: ptr<mut, ptr<mut, u8>>) -> f64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(endp);
    ensures normal resource_return_none();
};

extern fn my_pack_double(pck: ptr<mut, u8>, d: f64) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pck);
    ensures normal resource_borrowed(d);
    ensures normal resource_callback_registry_invoked(pck, _, _, _);
    ensures normal resource_return_none();
};

extern fn pack_num_forwarded(pck: ptr<mut, u8>, p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pck);
    ensures normal resource_borrowed(p);
    ensures normal resource_callback_registry_invoked(pck, _, _, _);
    ensures normal resource_return_none();
};
"#;
    let loaded = contracts(contract_src);
    let c_source = r#"
#define NULL ((void *)0)
struct packer { int dummy; };
extern double my_strtod(const char *s, char **endp);
extern int my_pack_double(struct packer *pck, double d);

void pack_num_forwarded(struct packer *pck, const char *p) {
    my_pack_double(pck, my_strtod(p, NULL));
}

void pack_num_unregistered(struct packer *pck, const char *p) {
    my_pack_double(pck, my_strtod(p, NULL));
}
"#;
    let (st, diag) = status_of(c_source, "pack_num_forwarded", &loaded);
    assert_eq!(st, AnalysisStatus::Safe, "forwarded: {diag}");
    let (st, diag) = status_of(c_source, "pack_num_unregistered", &loaded);
    assert_eq!(st, AnalysisStatus::Unknown, "unregistered: {diag}");
}
