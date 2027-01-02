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

//! Card `BOUNDS-ALLOCATION-SIZED-BY-ANOTHER-TYPE` (gateway rules 11s / 11u):
//! conformance boundary for heap allocations sized by a different type than
//! their pointee (`index_extent.rs`, `analyze_bounds_c11`, `check_bounds_report`).
//!
//! Negative fail-closed controls (never `Safe`):
//! - `flb_processor_instance` allocated via `flb_calloc(1, sizeof(struct flb_small_header))`
//!   (sized by a smaller type) stays `Unknown` with `bounds-missing-extent`.
//! - `flb_processor_instance` allocated via `flb_calloc(1, sizeof(struct flb_filter_instance))`
//!   (sized by another record type) stays `Unknown` with `bounds-missing-extent`.
//! - `flb_processor_instance` allocated via `my_malloc(sizeof(struct flb_small_header))`
//!   with an explicit cast stays `Unknown` with `bounds-missing-extent`.
//! - Even when a byte allocator carries `bounds_return_extent(n, bytes)`,
//!   casting its `unsigned char *` (`ptr<mut, u8>`) result to
//!   `struct flb_processor_instance *` is a type-changing `BitCast` and stays
//!   `Unknown` with `bounds-missing-extent`.
//! - Casting `&small` (`struct flb_small_header *`) to
//!   `struct flb_processor_instance *` is a type-changing `BitCast` and stays
//!   `Unknown` with `bounds-missing-extent`.
//! - Out-of-bounds access on a matching-type fixed array (`inst[1].id = 1;`)
//!   certifies `Unsafe` (never `Safe`).
//!
//! Positive controls (`Safe` with report recheck):
//! - Matching-type fixed automatic array (`struct flb_processor_instance inst[1];`)
//!   with proved in-bounds access `inst[0].id = 7;` certifies `Safe`.
//! - Matching-type address-of local (`struct flb_processor_instance *p = &inst;`)
//!   accessing `p->id` and `p->log_level` certifies `Safe`.
//! - Same-type byte allocator (`ptr<mut, u8>` with `bounds_return_extent(n, bytes)`)
//!   accessed through `unsigned char *` within `[0, n)` certifies `Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `typedef __SIZE_TYPE__ size_t;`,
//! `int`, no plain `long`, no `typedef enum`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::index_extent::{
    BoundsFunctionRow, BoundsUnitReport, analyze_bounds_c11, check_bounds_report, row_verdict,
};
use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_core::index_extent::{
    BoundsVerdict, Count, Decision, IndexFact, Refusal, byte_access, element_access,
};

// LLP64-safe declarations: use __SIZE_TYPE__ instead of unsigned long, and int fields.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;

struct flb_small_header {
    int id;
    int flags;
};

struct flb_processor_instance {
    int id;
    int log_level;
    int event_type;
    char name[32];
    void *alias;
    void *context;
    void *data;
    void *pu;
    void *p;
    void *config_map;
    void *log_decoder;
    void *log_encoder;
    void *cmt;
    int notification_channel;
    void *config;
};

struct flb_filter_instance {
    int id;
    int log_level;
    int event_type;
    char name[32];
    void *slot0;
    void *slot1;
    void *slot2;
    void *slot3;
    void *slot4;
    void *slot5;
    void *slot6;
    void *slot7;
    void *slot8;
    void *slot9;
    void *slot10;
    void *slot11;
    void *slot12;
    void *slot13;
    void *slot14;
    void *slot15;
    void *slot16;
    int notification_channel;
    void *config;
};

void *flb_calloc(size_t nmemb, size_t size);
void *my_malloc(size_t size);
unsigned char *byte_alloc(size_t n);
void record_marker(int v);
";

const BYTE_ALLOC_QV: &str = "\
module contract;
extern fn byte_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, bytes);
};
extern fn record_marker(v: i32) -> unit
contract {
    requires bounds_contract_v1;
    ensures normal bounds_preserves_extents();
};
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

fn analyze_with_contracts(
    source: &str,
    contracts: &BoundsContracts,
) -> (BoundsUnitReport, BoundsFunctionRow) {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = vec!["subject".to_owned()];
    let report = analyze_bounds_c11(&unit, &functions, contracts)
        .unwrap_or_else(|error| panic!("bounds consumer refused fixture: {error}\n{text}"));
    check_bounds_report(&report, &unit, &functions, contracts)
        .expect("bounds report rechecks cleanly");
    let row = report
        .row("subject")
        .unwrap_or_else(|| panic!("`subject` missing from bounds report: {report:#?}"))
        .clone();
    verdict_lock::record_running_case(&text, row.verdict, row.reasons.clone());
    (report, row)
}

fn analyze(source: &str) -> (BoundsUnitReport, BoundsFunctionRow) {
    analyze_with_contracts(source, &BoundsContracts::default())
}

fn byte_alloc_contracts() -> BoundsContracts {
    load_bounds_contract_sources(&BTreeMap::from([(
        "byte_alloc.qv".to_owned(),
        BYTE_ALLOC_QV.to_owned(),
    )]))
    .expect("byte_alloc bounds contract loads")
}

fn has_missing_extent(row: &BoundsFunctionRow) -> bool {
    row.reasons
        .iter()
        .any(|r| r.contains("bounds-missing-extent"))
        || row
            .accesses
            .iter()
            .any(|a| a.actual.contains("bounds-missing-extent"))
}

// ---------------------------------------------------------------------------
// Pure core decision controls (no Clang required)
// ---------------------------------------------------------------------------

#[test]
fn pure_unestablished_and_byte_access_boundaries() {
    // Unestablished allocation size never certifies in-bounds.
    assert_eq!(
        element_access(None, &IndexFact::Const(0)),
        Decision::Undecided(Refusal::MissingExtent)
    );

    // Byte-level discharge check: flb_processor_instance.config lies at 144..152.
    let limit = i64::MAX as u128;
    assert_eq!(byte_access(16, 144, 8, limit), Decision::OutOfBounds);
    assert_eq!(byte_access(151, 144, 8, limit), Decision::OutOfBounds);
    assert_eq!(byte_access(152, 144, 8, limit), Decision::InBounds);
    assert_eq!(byte_access(216, 144, 8, limit), Decision::InBounds);

    // Matching-type single-element extent: index 0 in bounds, index 1 out of bounds.
    assert_eq!(
        element_access(Some(&Count::Const(1)), &IndexFact::Const(0)),
        Decision::InBounds
    );
    assert_eq!(
        element_access(Some(&Count::Const(1)), &IndexFact::Const(1)),
        Decision::OutOfBounds
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls (never Safe)
// ---------------------------------------------------------------------------

#[test]
fn flb_processor_allocated_by_smaller_type_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze(
        "int subject(void) {\n\
         \tstruct flb_processor_instance *instance = flb_calloc(1, sizeof(struct flb_small_header));\n\
         \tif (!instance) return -1;\n\
         \tinstance->id = 1;\n\
         \tinstance->config = (void *)0;\n\
         \treturn instance->id;\n\
         }",
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row_verdict(&row), BoundsVerdict::Safe);
    assert!(
        has_missing_extent(&row),
        "expected bounds-missing-extent for allocation sized by smaller type: {row:#?}"
    );
}

#[test]
fn flb_processor_allocated_by_filter_type_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze(
        "int subject(void) {\n\
         \tstruct flb_processor_instance *instance = flb_calloc(1, sizeof(struct flb_filter_instance));\n\
         \tif (!instance) return -1;\n\
         \tinstance->id = 1;\n\
         \tinstance->log_level = 3;\n\
         \tinstance->config = (void *)0;\n\
         \treturn instance->id;\n\
         }",
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row_verdict(&row), BoundsVerdict::Safe);
    assert!(
        has_missing_extent(&row),
        "expected bounds-missing-extent for flb_filter_instance-sized allocation: {row:#?}"
    );
}

#[test]
fn malloc_sized_by_smaller_type_with_explicit_cast_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze(
        "int subject(void) {\n\
         \tstruct flb_processor_instance *instance = (struct flb_processor_instance *)my_malloc(sizeof(struct flb_small_header));\n\
         \tif (!instance) return -1;\n\
         \tinstance->id = 42;\n\
         \treturn instance->id;\n\
         }",
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row_verdict(&row), BoundsVerdict::Safe);
    assert!(
        has_missing_extent(&row),
        "expected bounds-missing-extent for malloc sized by smaller type: {row:#?}"
    );
}

#[test]
fn contracted_byte_alloc_cast_to_record_pointer_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = byte_alloc_contracts();
    let (_, row) = analyze_with_contracts(
        "int subject(void) {\n\
         \tstruct flb_processor_instance *instance = (struct flb_processor_instance *)byte_alloc(sizeof(struct flb_small_header));\n\
         \tif (!instance) return -1;\n\
         \tinstance->id = 1;\n\
         \tinstance->config = (void *)0;\n\
         \treturn instance->id;\n\
         }",
        &contracts,
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row_verdict(&row), BoundsVerdict::Safe);
    assert!(
        has_missing_extent(&row),
        "expected type-changing BitCast from contracted byte_alloc to fail closed: {row:#?}"
    );
}

#[test]
fn address_of_smaller_type_cast_to_larger_record_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze(
        "int subject(void) {\n\
         \tstruct flb_small_header small;\n\
         \tsmall.id = 1;\n\
         \tstruct flb_processor_instance *instance = (struct flb_processor_instance *)&small;\n\
         \tinstance->id = 2;\n\
         \treturn instance->id;\n\
         }",
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row_verdict(&row), BoundsVerdict::Safe);
    assert!(
        has_missing_extent(&row),
        "expected BitCast of &small to struct flb_processor_instance * to fail closed: {row:#?}"
    );
}

#[test]
fn matching_type_fixed_array_oob_certifies_unsafe() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze(
        "void subject(void) {\n\
         \tstruct flb_processor_instance inst[1];\n\
         \tinst[1].id = 1;\n\
         }",
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unsafe, "{row:#?}");
    assert_ne!(row_verdict(&row), BoundsVerdict::Safe);
}

// ---------------------------------------------------------------------------
// Positive controls (Safe with report recheck)
// ---------------------------------------------------------------------------

#[test]
fn matching_type_fixed_array_in_bounds_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze(
        "int subject(void) {\n\
         \tstruct flb_processor_instance inst[1];\n\
         \tinst[0].id = 7;\n\
         \tinst[0].log_level = 2;\n\
         \treturn inst[0].id;\n\
         }",
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
}

#[test]
fn matching_type_address_of_local_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze(
        "int subject(void) {\n\
         \tstruct flb_processor_instance inst;\n\
         \tstruct flb_processor_instance *p = &inst;\n\
         \tp->id = 7;\n\
         \tp->log_level = 2;\n\
         \treturn p->id;\n\
         }",
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
}

#[test]
fn contracted_byte_alloc_same_type_access_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = byte_alloc_contracts();
    let (_, row) = analyze_with_contracts(
        "unsigned char subject(void) {\n\
         \tunsigned char *buf = byte_alloc(16);\n\
         \tif (!buf) return 0;\n\
         \tbuf[0] = 1;\n\
         \tbuf[15] = 2;\n\
         \trecord_marker(1);\n\
         \treturn buf[0];\n\
         }",
        &contracts,
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
}
