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

//! Card **W47-ACCESS-PATH-POSITION-RESIDUALS**: LLP64-safe conformance suite
//! for condition, return, and call-actual shapes refused by the typed
//! access-path position reader.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S { int a; void *p; };
void *q_alloc(void);
void q_free(void *p);
void r_sink_int(int x);
";

const CONTRACTS: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn r_sink_int(x: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "invalid explicit Clang: {reason}"
            );
            false
        }
    }
}

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w47_access_path_position_residuals.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("load contracts")
}

fn is_safe(body: &str) -> bool {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let res = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .expect("fixture must parse");
    match res {
        UnrestrictedLegacyResult::Safe(cert) => {
            check_legacy_safety_certificate(&cert).expect("certificate must recheck");
            true
        }
        _ => false,
    }
}

#[test]
fn negative_condition_reading_freed_pointer_not_safe() {
    if !clang_available() {
        return;
    }
    assert!(!is_safe(
        "int subject(void) { struct S *s = q_alloc(); q_free(s); if (s->a > 0) return 1; return 0; }"
    ));
}

#[test]
fn negative_return_reading_freed_pointer_not_safe() {
    if !clang_available() {
        return;
    }
    assert!(!is_safe(
        "int subject(void) { struct S *s = q_alloc(); q_free(s); return s->a; }"
    ));
}

#[test]
fn negative_pointer_arith_cast_deref_in_return_and_condition_not_safe() {
    if !clang_available() {
        return;
    }
    assert!(!is_safe(
        "int subject(void) { void *p = q_alloc(); int v = *(int *)((char *)p + 4); q_free(p); return v; }"
    ));
    assert!(!is_safe(
        "int subject(void *p) { if (*(int *)((char *)p + 4)) return 1; return 0; }"
    ));
}

#[test]
fn negative_side_effectful_pointer_member_assignment_in_condition_not_safe() {
    if !clang_available() {
        return;
    }
    assert!(!is_safe(
        "int subject(struct S *s) { if ((s->p = q_alloc()) != (void *)1) return 1; return 0; }"
    ));
}

#[test]
fn negative_custody_taking_place_actual_not_safe() {
    if !clang_available() {
        return;
    }
    assert!(!is_safe("void subject(struct S *s) { q_free(s->p); }"));
}

#[test]
fn positive_clean_typed_scalar_member_reads_certify_safe() {
    if !clang_available() {
        return;
    }
    assert!(is_safe(
        "int subject(struct S *s) { if (s->a > 0) return 1; return 0; }"
    ));
    assert!(is_safe("int subject(struct S *s) { return s->a; }"));
    assert!(is_safe("void subject(struct S *s) { r_sink_int(s->a); }"));
}
