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

//! Card **W47-FIELDS-BY-MEMBER-VOID-ESCAPES** — LLP64-safe conformance suite
//! verifying fail-closed tracking when an instance pointer escapes through
//! `void *` or a cast to another type, contrasted with a typed non-escaping
//! positive control:
//!
//! 1. **Typed dispatch & record-view census (`typed_dispatch_census`)**:
//!    * Converting a `struct flb_input_instance *` to `void *` as a call
//!      argument (`keep(ins)`), storing it into a `void *` struct member
//!      (`holder->slot = ins`), or casting it to another object type
//!      (`(struct other_ctx *) ins`) or byte view (`(unsigned char *) ins`)
//!      is explicitly recorded in `TypedFacts::record_views` (never silently
//!      dropped).
//!    * An explicit cast on a dispatch's object path
//!      (`((struct flb_input_instance *) raw)->p->cb_pre_run(...)`) is marked
//!      `TypedRecord::Unmatched` (fail-closed, never narrowed to a single
//!      record).
//!    * A typed, non-escaping dispatch (`ins->p->cb_pre_run(ins)`) records
//!      `TypedRecord::Record("struct flb_input_plugin")` with zero non-member
//!      record views.
//! 2. **Per-unit C11 gateway resource analysis (`analyze_unrestricted_c11`)**:
//!    * Instance pointer escaping through `void *` to an uncontracted sink,
//!      stored into an external `void *` member without local readback, cast
//!      to another struct pointer type and passed to an uncontracted consumer,
//!      or converted to an `unsigned char *` byte view fails closed as
//!      `Unknown` (never `Safe`).
//!    * Positive control: a typed, non-escaping instance pointer used through
//!      a borrowed contract and cleanly released certifies `Safe` with a
//!      recheckable safety certificate.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`,
//! `-> unit`, `ptr<mut, u8>`, `resource_released(p, nonnull)`, no plain
//! `long`/`unsigned long` at contract positions, no `typedef enum`, no hosted
//! headers).

use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_c_gateway::typed_dispatch_census::{
    TypedFacts, TypedOptions, TypedRecord, TypedUnit, read_units,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

static SCRATCH_COUNTER: AtomicUsize = AtomicUsize::new(0);

const CONTRACTS: &str = "\
module contract;\n\
extern fn inst_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn inst_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn inst_use_typed(p: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` and `int` match Clang's target
// model on both LP64 Linux and LLP64 Windows MSVC; no plain `long` at
// contract positions, no `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
struct flb_input_instance {\n\
    int threaded;\n\
    int runs_in_coroutine;\n\
    void *data;\n\
};\n\
struct other_ctx {\n\
    int tag;\n\
};\n\
struct void_holder {\n\
    void *slot;\n\
};\n\
struct flb_input_instance *inst_alloc(my_size_t n);\n\
void inst_free(struct flb_input_instance *p);\n\
int inst_use_typed(struct flb_input_instance *p);\n\
void opaque_void_sink(void *p);\n\
void opaque_other_sink(struct other_ctx *o);\n\
void opaque_holder_sink(struct void_holder *h);\n\
void opaque_byte_sink(unsigned char *b);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w47_fields_by_member_void_escapes.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent w47_fields_by_member_void_escapes test: {reason}");
            false
        }
    }
}

fn analyze_gateway(body: &str) -> (&'static str, Vec<LegacyDiagnosticKind>) {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));

    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let summary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let diagnostics = summary
        .and_then(|summary| summary.functions.get("w"))
        .map(|function| {
            function
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.kind.clone())
                .collect()
        })
        .unwrap_or_default();
    (status, diagnostics)
}

fn read_typed_fixture(label: &str, source: &str) -> TypedFacts {
    let seq = SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "qcore-w47-void-escapes-{}-{label}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch directory");
    let file = dir.join("unit.c");
    fs::write(&file, source).expect("write C fixture");
    let unit = TypedUnit {
        file: file.clone(),
        directory: dir.clone(),
        arguments: vec![
            "-x".to_owned(),
            "c".to_owned(),
            file.to_string_lossy().into_owned(),
        ],
    };
    let options = TypedOptions {
        record_views: vec!["struct flb_input_instance".to_owned()],
        ..TypedOptions::default()
    };
    let facts = read_units(&[unit], &dir, &options, 1);
    let _ = fs::remove_dir_all(&dir);
    assert!(
        facts.failures.is_empty(),
        "{label}: Clang typed reading failed: {:?}",
        facts.failures
    );
    facts
}

#[test]
fn typed_census_records_void_escapes_cross_type_casts_and_byte_views() {
    if !clang_available() {
        return;
    }
    // LLP64-safe fixture: `int` and pointer types only, no plain `long`.
    let source = "\
struct flb_input_instance { int threaded; int runs_in_coroutine; };\n\
struct other_ctx { int tag; };\n\
struct void_holder { void *slot; };\n\
void keep(void *p);\n\
void flb_free(void *p);\n\
void escape_cases(struct flb_input_instance *ins, struct void_holder *holder) {\n\
    keep(ins);\n\
    holder->slot = ins;\n\
    struct other_ctx *other = (struct other_ctx *) ins;\n\
    unsigned char *bytes = (unsigned char *) ins;\n\
    (void) other;\n\
    (void) bytes;\n\
    flb_free(ins);\n\
}\n";
    let facts = read_typed_fixture("escapes", source);
    assert!(
        facts
            .record_views_read
            .contains("struct flb_input_instance"),
        "record_views_read must include struct flb_input_instance: {:?}",
        facts.record_views_read
    );
    let views = facts
        .record_views
        .get("struct flb_input_instance")
        .expect("record_views for struct flb_input_instance");

    assert!(
        views.iter().any(|v| v.contains("conv:void*|arg:keep")),
        "void * argument escape must be recorded: {views:#?}"
    );
    assert!(
        views.iter().any(|v| v.contains("conv:void*|value")),
        "void * member-store escape must be recorded: {views:#?}"
    );
    assert!(
        views
            .iter()
            .any(|v| v.contains("conv:struct other_ctx*|value")),
        "cross-type cast escape must be recorded: {views:#?}"
    );
    assert!(
        views
            .iter()
            .any(|v| v.contains("conv:unsigned char*|value")),
        "byte-view cast must be recorded: {views:#?}"
    );
    assert!(
        views.iter().any(|v| v.contains("conv:void*|arg:flb_free")),
        "release conversion must be recorded for classification: {views:#?}"
    );
}

#[test]
fn typed_census_explicit_cast_on_dispatch_path_is_unmatched_vs_clean_typed_dispatch() {
    if !clang_available() {
        return;
    }
    // LLP64-safe fixture: `int` and pointer types only, no plain `long`.
    let cast_source = "\
struct flb_input_instance;\n\
struct flb_input_plugin { int (*cb_pre_run)(struct flb_input_instance *); };\n\
struct flb_input_instance { struct flb_input_plugin *p; int runs_in_coroutine; };\n\
int dispatch_via_cast(void *raw) {\n\
    return ((struct flb_input_instance *) raw)->p->cb_pre_run((struct flb_input_instance *) raw);\n\
}\n";
    let cast_facts = read_typed_fixture("cast-dispatch", cast_source);
    let cast_records: Vec<&TypedRecord> = cast_facts
        .dispatches
        .values()
        .flat_map(|set| set.iter())
        .collect();
    assert!(
        !cast_records.is_empty(),
        "expected a dispatch entry for cast_source: {:?}",
        cast_facts.dispatches
    );
    assert!(
        cast_records
            .iter()
            .all(|rec| matches!(rec, TypedRecord::Unmatched(_))),
        "explicit cast on dispatch object path must fail closed as Unmatched: {cast_records:?}"
    );

    let clean_source = "\
struct flb_input_instance;\n\
struct flb_input_plugin { int (*cb_pre_run)(struct flb_input_instance *); };\n\
struct flb_input_instance { struct flb_input_plugin *p; int runs_in_coroutine; };\n\
int dispatch_clean(struct flb_input_instance *ins) {\n\
    return ins->p->cb_pre_run(ins);\n\
}\n";
    let clean_facts = read_typed_fixture("clean-dispatch", clean_source);
    let clean_records: Vec<&TypedRecord> = clean_facts
        .dispatches
        .values()
        .flat_map(|set| set.iter())
        .collect();
    assert_eq!(
        clean_records,
        vec![&TypedRecord::Record("struct flb_input_plugin".to_owned())],
        "typed non-escaping dispatch must resolve to struct flb_input_plugin"
    );
    assert!(
        clean_facts
            .record_views
            .get("struct flb_input_instance")
            .is_none_or(|v| v.is_empty()),
        "typed non-escaping dispatch must record zero non-member views: {:?}",
        clean_facts.record_views
    );
}

#[test]
fn gateway_void_and_cross_type_escapes_fail_closed_unknown() {
    if !clang_available() {
        return;
    }

    // 1. Instance pointer escapes through `void *` to an uncontracted sink.
    let (status, diags) = analyze_gateway(
        "int w(void) {\n\
             struct flb_input_instance *ins = inst_alloc(64);\n\
             if (!ins) { return -1; }\n\
             opaque_void_sink((void *) ins);\n\
             inst_free(ins);\n\
             return 0;\n\
         }",
    );
    assert_eq!(
        status, "Unknown",
        "void * argument escape must fail closed as Unknown, got {status} ({diags:?})"
    );

    // 2. Instance pointer stored into a `void *` member of an escaping holder.
    let (status, diags) = analyze_gateway(
        "int w(struct void_holder *holder) {\n\
             struct flb_input_instance *ins = inst_alloc(64);\n\
             if (!ins) { return -1; }\n\
             holder->slot = (void *) ins;\n\
             opaque_holder_sink(holder);\n\
             inst_free(ins);\n\
             return 0;\n\
         }",
    );
    assert_eq!(
        status, "Unknown",
        "void * member-store escape must fail closed as Unknown, got {status} ({diags:?})"
    );

    // 3. Instance pointer cast to another struct pointer type and passed out.
    let (status, diags) = analyze_gateway(
        "int w(void) {\n\
             struct flb_input_instance *ins = inst_alloc(64);\n\
             if (!ins) { return -1; }\n\
             struct other_ctx *other = (struct other_ctx *) ins;\n\
             opaque_other_sink(other);\n\
             inst_free(ins);\n\
             return 0;\n\
         }",
    );
    assert_eq!(
        status, "Unknown",
        "cross-type pointer cast escape must fail closed as Unknown, got {status} ({diags:?})"
    );

    // 4. Instance pointer cast to `unsigned char *` byte view.
    let (status, diags) = analyze_gateway(
        "int w(void) {\n\
             struct flb_input_instance *ins = inst_alloc(64);\n\
             if (!ins) { return -1; }\n\
             unsigned char *bytes = (unsigned char *) ins;\n\
             opaque_byte_sink(bytes);\n\
             inst_free(ins);\n\
             return 0;\n\
         }",
    );
    assert_eq!(
        status, "Unknown",
        "byte-view cast must fail closed as Unknown, got {status} ({diags:?})"
    );
}

#[test]
fn gateway_positive_control_typed_non_escaping_instance_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (status, diags) = analyze_gateway(
        "int w(void) {\n\
             struct flb_input_instance *ins = inst_alloc(64);\n\
             if (!ins) { return -1; }\n\
             int rc = inst_use_typed(ins);\n\
             inst_free(ins);\n\
             return rc;\n\
         }",
    );
    assert_eq!(
        status, "Safe",
        "typed non-escaping instance pointer with clean custody must certify Safe, got {status} ({diags:?})"
    );
}
