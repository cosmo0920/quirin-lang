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

//! Card **AG1-POINTER-TYPEDEF-MEMBER** (gateway rule 68 + defining-typedef
//! `enum` pointer extension):
//!
//! * A record member declared through an agreeing single-level object pointer
//!   typedef (`typedef char *cfl_sds_t; cfl_sds_t name;`, chained aliases, or
//!   a pointer typedef to a defining-typedef `enum`) joins the single-pointer
//!   and borrowable member classes.
//! * A record member declared as a single pointer to an agreeing
//!   defining-typedef `enum` (`typedef enum { ... } ack_t; ack_t *types;`,
//!   tagged/untagged/const/chained) joins `single_pointer_fields` (matching
//!   `enum TAG *types;`), enabling both O04-B08 aggregate stores and
//!   sub-object / neutral-position / chain consumers.
//! * Fail-closed controls: function-pointer typedefs, multi-level pointer
//!   typedefs (`char **`, `cfl_sds_t *`, `ack_t **`), `volatile` qualifiers,
//!   `void *` typedefs, and leaks stay non-`Safe`.
//!
//! All contracts here are synthetic test assumptions.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const GATE: &str = "indirect memory access is outside the resource projection";

const CONTRACTS: &str = "\
module contract;\n\
extern fn obj_alloc() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn obj_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn sds_create(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn buf_calloc(n: usize, sz: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_borrowed(sz); ensures normal resource_return_owned(nullable); };";

// Note: `__SIZE_TYPE__` is used for `size_t` so the fixture is identical on
// LP64 (Linux) and LLP64 (Windows MSVC). Enum typedefs are never placed at
// contract positions (contracts take/return `void *` / `usize`).
const DECLARATIONS: &str = "\
typedef char *cfl_sds_t;\n\
typedef cfl_sds_t alias_sds_t;\n\
typedef char **pp_char_t;\n\
typedef cfl_sds_t *ptr_to_sds_t;\n\
typedef void *void_handle_t;\n\
typedef volatile char *vol_char_ptr_t;\n\
typedef volatile cfl_sds_t vol_sds_t;\n\
typedef int (*fn_cb_t)(int);\n\
typedef enum { ACK_ACCEPT = 0, ACK_RELEASE = 1 } ack_t;\n\
typedef enum ack_named_e { ACK_N0 = 0, ACK_N1 = 1 } named_ack_t;\n\
typedef ack_t alias_ack_t;\n\
typedef ack_t *ack_ptr_t;\n\
typedef volatile ack_t vol_ack_t;\n\
struct scope_s {\n\
    cfl_sds_t name;\n\
    alias_sds_t alias_name;\n\
    pp_char_t pp;\n\
    ptr_to_sds_t psds;\n\
    void_handle_t vh;\n\
    vol_char_ptr_t vcp;\n\
    vol_sds_t vsds;\n\
    fn_cb_t cb;\n\
    int n;\n\
};\n\
struct batch_s {\n\
    ack_t *types;\n\
    const ack_t *ctypes;\n\
    named_ack_t *ntypes;\n\
    alias_ack_t *atypes;\n\
    ack_ptr_t ptypes;\n\
    ack_t **p_types;\n\
    volatile ack_t *v_types;\n\
    ack_t *volatile cv_types;\n\
    vol_ack_t *va_types;\n\
    int n;\n\
};\n\
void *obj_alloc(void);\n\
void obj_free(void *p);\n\
char *sds_create(const char *s);\n\
void *buf_calloc(__SIZE_TYPE__ n, __SIZE_TYPE__ sz);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "ag1_pointer_typedef_member.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent AG1-POINTER-TYPEDEF-MEMBER test: {reason}");
            false
        }
    }
}

fn run(body: &str) -> (AnalysisStatus, Vec<String>) {
    let text = format!("{DECLARATIONS}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    let function = &summary.functions["subject"];
    let run: (AnalysisStatus, Vec<String>) = (
        function.status,
        function
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    );
    verdict_lock::record_running_case(&text, &format!("{:?}", run.0), run.1.clone());
    run
}

fn assert_safe(body: &str) {
    assert_eq!(run(body), (AnalysisStatus::Safe, Vec::new()), "{body}");
}

fn assert_not_safe(body: &str) -> (AnalysisStatus, Vec<String>) {
    let result = run(body);
    assert_ne!(result.0, AnalysisStatus::Safe, "{body}: {:?}", result.1);
    result
}

fn assert_keeps_gate(body: &str) {
    let (_, diagnostics) = assert_not_safe(body);
    assert!(
        diagnostics.iter().any(|d| d == GATE),
        "{body}: {diagnostics:?}"
    );
}

#[test]
fn pointer_typedef_and_chained_alias_members_link_on_acquired_local() {
    if !clang_available() {
        return;
    }
    // `ctr_instrumentation_scope_create` shape: `cfl_sds_t name;`.
    assert_safe(
        "struct scope_s *subject(const char *s) { struct scope_s *ins = obj_alloc(); ins->n = 0; ins->name = sds_create(s); return ins; }",
    );
    // Chained pointer typedef (`typedef cfl_sds_t alias_sds_t;`).
    assert_safe(
        "struct scope_s *subject(const char *s) { struct scope_s *ins = obj_alloc(); ins->n = 0; ins->alias_name = sds_create(s); return ins; }",
    );
    // Acquired and explicitly released.
    assert_safe(
        "void subject(const char *s) { struct scope_s *ins = obj_alloc(); ins->name = sds_create(s); obj_free(ins->name); obj_free(ins); }",
    );
}

#[test]
fn defining_typedef_enum_pointer_members_are_admitted() {
    if !clang_available() {
        return;
    }
    // `rd_kafka_share_ack_batch_entry_new` shape: untagged, const, tagged,
    // chained defining-typedef enum pointers, and pointer typedef to enum.
    for field in ["types", "ctypes", "ntypes", "atypes", "ptypes"] {
        assert_safe(&format!(
            "struct batch_s *subject(__SIZE_TYPE__ n) {{ struct batch_s *entry = obj_alloc(); entry->n = 0; entry->{field} = buf_calloc(n, sizeof(ack_t)); return entry; }}"
        ));
    }
    // Explicit release of the linked defining-typedef enum pointer member.
    assert_safe(
        "void subject(__SIZE_TYPE__ n) { struct batch_s *entry = obj_alloc(); entry->types = buf_calloc(n, sizeof(ack_t)); obj_free(entry->types); obj_free(entry); }",
    );
    // Sub-object null store on a formal exercises `single_pointer_fields`
    // beyond O04-B08 (not covered by rule 68b alone).
    for field in ["types", "ntypes", "atypes", "ptypes"] {
        assert_safe(&format!(
            "void subject(struct batch_s *entry) {{ entry->{field} = 0; }}"
        ));
    }
}

#[test]
fn fail_closed_controls_stay_refused() {
    if !clang_available() {
        return;
    }
    // Multi-level pointer typedefs (`char **`, `cfl_sds_t *`), `void *`
    // typedef, `volatile` pointer typedefs, and function-pointer typedefs.
    for field in ["pp", "psds", "vh", "vcp", "vsds"] {
        assert_keeps_gate(&format!(
            "struct scope_s *subject(const char *s) {{ struct scope_s *ins = obj_alloc(); ins->n = 0; ins->{field} = (void *)sds_create(s); return ins; }}"
        ));
    }
    assert_keeps_gate(
        "struct scope_s *subject(void) { struct scope_s *ins = obj_alloc(); ins->cb = 0; return ins; }",
    );
    // Pointer-to-pointer and `volatile` over a defining-typedef enum.
    for field in ["p_types", "v_types", "cv_types", "va_types"] {
        assert_keeps_gate(&format!(
            "struct batch_s *subject(__SIZE_TYPE__ n) {{ struct batch_s *entry = obj_alloc(); entry->n = 0; entry->{field} = buf_calloc(n, sizeof(ack_t)); return entry; }}"
        ));
    }
    // Overwriting a linked member or freeing the owner without freeing the
    // linked member is a leak, never `Safe`.
    assert_not_safe(
        "struct batch_s *subject(__SIZE_TYPE__ n) { struct batch_s *entry = obj_alloc(); entry->types = buf_calloc(n, sizeof(ack_t)); entry->types = 0; return entry; }",
    );
    assert_not_safe(
        "void subject(__SIZE_TYPE__ n) { struct batch_s *entry = obj_alloc(); entry->types = buf_calloc(n, sizeof(ack_t)); obj_free(entry); }",
    );
}

/// Every case above, replayed and pinned by
/// `locks/ag1_pointer_typedef_member.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ag1_pointer_typedef_member",
        "subject",
        "ag1_pointer_typedef_member",
        &verdict_lock::canonical_contracts_sha256(&[("ag1_pointer_typedef_member.qv", CONTRACTS)]),
        &[
            (
                "pointer_typedef_and_chained_alias_members_link_on_acquired_local",
                pointer_typedef_and_chained_alias_members_link_on_acquired_local as fn(),
            ),
            (
                "defining_typedef_enum_pointer_members_are_admitted",
                defining_typedef_enum_pointer_members_are_admitted as fn(),
            ),
            (
                "fail_closed_controls_stay_refused",
                fail_closed_controls_stay_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/ag1_pointer_typedef_member.verdicts.lock"
    ));
}
