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

//! Card **W43-INDEX-TRAVERSAL-STEP-UNTYPED**: counter and pointer steps in
//! functions whose unrelated sibling declarations make
//! `FunctionTypes::is_readable()` false, or whose stepped variable is a
//! typedef'd scalar (`__SIZE_TYPE__`, `uint32_t`, `ssize_t`) or a
//! `const`-/`restrict`-qualified single-level pointer.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` / `__PTRDIFF_TYPE__` / `int` /
//! `void *`, no plain `long` at contract positions, no `typedef enum`, no
//! hosted headers, no line-number pins, and each test function in its own
//! `source` string).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn x_open() -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(sentinel);\n\
    ensures normal resource_return_kind(descriptor);\n\
};\n\
extern fn x_close(fd: i32) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(fd, valid);\n\
    ensures normal resource_kind(fd, descriptor);\n\
    ensures normal resource_return_none();\n\
};\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "index_traversal_step_untyped.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn analyze(source: &str, function: &str) -> AnalysisStatus {
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        function,
        &contracts(),
        &format!("entry: {function}"),
    )
    .unwrap_or_else(|err| panic!("fixture `{function}` rejected by Clang: {err:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate must recheck cleanly");
            AnalysisStatus::Safe
        }
        UnrestrictedLegacyResult::Unsafe(_) => AnalysisStatus::Unsafe,
        UnrestrictedLegacyResult::Unknown { .. } => AnalysisStatus::Unknown,
    }
}

// -- Positive controls: clean scalar & single-level pointer steps alongside
//    unrelated opaque/unreadable local declarations -> Safe -------------------

#[test]
fn size_type_counter_steps_alongside_function_pointer_local_certify() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    // `__SIZE_TYPE__` expands to `unsigned long` on LP64 and `unsigned long long` on LLP64.
    let source = "\
        void w(__SIZE_TYPE__ n, int (*cb)(int)) {\n\
            __SIZE_TYPE__ i = 0;\n\
            while (i < n) {\n\
                i++;\n\
                ++i;\n\
                i += 2;\n\
            }\n\
        }\n";
    assert_eq!(analyze(source, "w"), AnalysisStatus::Safe);
}

#[test]
fn typedef_scalar_counter_steps_alongside_struct_with_callback_certify() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    // Typedef'd scalar counters using `__SIZE_TYPE__` and `__PTRDIFF_TYPE__` for LLP64 parity.
    let source = "\
        typedef __SIZE_TYPE__ my_size_t;\n\
        typedef __PTRDIFF_TYPE__ my_ssize_t;\n\
        typedef unsigned int my_u32_t;\n\
        struct cb_holder { int (*cb)(int); int tag; };\n\
        void w(my_size_t n, int (*local_cb)(int)) {\n\
            struct cb_holder holder;\n\
            my_size_t i = 0;\n\
            my_ssize_t d = 0;\n\
            my_u32_t u = 0;\n\
            while (i < n) {\n\
                i++;\n\
                ++d;\n\
                u += 2;\n\
            }\n\
        }\n";
    assert_eq!(analyze(source, "w"), AnalysisStatus::Safe);
}

#[test]
fn single_level_const_and_restrict_pointer_steps_alongside_opaque_local_certify() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let source = "\
        void w(const char *s, const char *end, int (*cb)(int)) {\n\
            const char * restrict p = s;\n\
            while (p < end) {\n\
                p++;\n\
                p += 1;\n\
            }\n\
        }\n";
    assert_eq!(analyze(source, "w"), AnalysisStatus::Safe);
}

#[test]
fn tracked_allocation_alias_pointer_step_alongside_opaque_local_certifies() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    // `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64.
    let source = "\
        char *x_alloc(__SIZE_TYPE__ n);\n\
        void x_free(void *p);\n\
        void w(__SIZE_TYPE__ n, int (*cb)(int)) {\n\
            char *buf = x_alloc(n);\n\
            if (!buf) { return; }\n\
            char *p = buf;\n\
            p++;\n\
            p += 1;\n\
            x_free(buf);\n\
        }\n";
    assert_eq!(analyze(source, "w"), AnalysisStatus::Safe);
}

// -- Negative fail-closed controls -> non-Safe --------------------------------

#[test]
fn void_pointer_step_stays_refused() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let source = "\
        void w(void *s) {\n\
            int (*cb)(int);\n\
            void *p = s;\n\
            p++;\n\
        }\n";
    assert_ne!(analyze(source, "w"), AnalysisStatus::Safe);
}

#[test]
fn double_pointer_step_stays_refused() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let source = "\
        void w(char **argv) {\n\
            int (*cb)(int);\n\
            char **pp = argv;\n\
            pp++;\n\
        }\n";
    assert_ne!(analyze(source, "w"), AnalysisStatus::Safe);
}

#[test]
fn volatile_counter_step_stays_refused() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let source = "\
        void w(void) {\n\
            int (*cb)(int);\n\
            volatile int v = 0;\n\
            v++;\n\
        }\n";
    assert_ne!(analyze(source, "w"), AnalysisStatus::Safe);
}

#[test]
fn atomic_counter_step_stays_refused() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let source = "\
        void w(void) {\n\
            int (*cb)(int);\n\
            _Atomic int a = 0;\n\
            a++;\n\
        }\n";
    assert_ne!(analyze(source, "w"), AnalysisStatus::Safe);
}

#[test]
fn descriptor_counter_step_stays_refused() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let source = "\
        int x_open(void);\n\
        int x_close(int fd);\n\
        void w(void) {\n\
            int (*cb)(int);\n\
            int fd = x_open();\n\
            if (fd < 0) { return; }\n\
            fd++;\n\
            x_close(fd);\n\
        }\n";
    assert_ne!(analyze(source, "w"), AnalysisStatus::Safe);
}

#[test]
fn stepping_sole_name_of_tracked_allocation_stays_refused() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    // `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64.
    let source = "\
        char *x_alloc(__SIZE_TYPE__ n);\n\
        void x_free(void *p);\n\
        void w(__SIZE_TYPE__ n) {\n\
            int (*cb)(int);\n\
            char *p = x_alloc(n);\n\
            if (!p) { return; }\n\
            p++;\n\
            x_free(p);\n\
        }\n";
    assert_ne!(analyze(source, "w"), AnalysisStatus::Safe);
}

/// Every case above, replayed and pinned by
/// `locks/index_traversal_step_untyped.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "index_traversal_step_untyped",
        "per-case",
        "index_traversal_step_untyped",
        &verdict_lock::canonical_contracts_sha256(&[(
            "index_traversal_step_untyped.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "size_type_counter_steps_alongside_function_pointer_local_certify",
                size_type_counter_steps_alongside_function_pointer_local_certify as fn(),
            ),
            (
                "typedef_scalar_counter_steps_alongside_struct_with_callback_certify",
                typedef_scalar_counter_steps_alongside_struct_with_callback_certify as fn(),
            ),
            (
                "single_level_const_and_restrict_pointer_steps_alongside_opaque_local_certify",
                single_level_const_and_restrict_pointer_steps_alongside_opaque_local_certify
                    as fn(),
            ),
            (
                "tracked_allocation_alias_pointer_step_alongside_opaque_local_certifies",
                tracked_allocation_alias_pointer_step_alongside_opaque_local_certifies as fn(),
            ),
            (
                "void_pointer_step_stays_refused",
                void_pointer_step_stays_refused as fn(),
            ),
            (
                "double_pointer_step_stays_refused",
                double_pointer_step_stays_refused as fn(),
            ),
            (
                "volatile_counter_step_stays_refused",
                volatile_counter_step_stays_refused as fn(),
            ),
            (
                "atomic_counter_step_stays_refused",
                atomic_counter_step_stays_refused as fn(),
            ),
            (
                "descriptor_counter_step_stays_refused",
                descriptor_counter_step_stays_refused as fn(),
            ),
            (
                "stepping_sole_name_of_tracked_allocation_stays_refused",
                stepping_sole_name_of_tracked_allocation_stays_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/index_traversal_step_untyped.verdicts.lock"
    ));
}
