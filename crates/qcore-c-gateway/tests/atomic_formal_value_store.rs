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

//! Card CG19-ATOMIC-FORMAL-VALUE-STORE-OUT-PARAMETER (gateway rule 11i):
//! scalar `_Atomic` stores of a formal's value through a pointer formal
//! (`*a = v;`) route through rule 11i just like `*a = 2;`, while
//! pointer-valued `_Atomic` stores, freed/unchecked-nullable `_Atomic` bases,
//! tracked-descriptor stores, and non-atomic pointer out-parameter checks
//! remain strictly fail-closed.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::*;

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g_function(source: &str, function: &str) -> G {
    let run = clang_gap::g_function(source, function);
    verdict_lock::record_running_case(
        &format!(
            "// entry: {function}\n{}\n{source}\n",
            clang_gap::DECLARATIONS
        ),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

/// Positive controls: scalar `_Atomic` stores of a scalar formal or literal
/// through a pointer formal are routed through rule 11i and certify `Safe`
/// (with certificate recheck performed by `g_function`).
#[test]
fn scalar_atomic_formal_value_stores_are_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void w(_Atomic int *a, int v) { *a = v; }",
        "void w(_Atomic unsigned int *a, unsigned int v) { *a = v; }",
        "void w(_Atomic int *a) { *a = 2; }",
        "void w(_Atomic int *a) { *a = 0; }",
    ] {
        let run = g_function(source, "w");
        assert!(run.safe(), "{source}: {run:?}");
    }
}

/// Fail-closed negative controls: pointer-valued `_Atomic` stores
/// (`_Atomic(void *) *a; *a = p;` with a formal or tracked/owned pointer),
/// freed `_Atomic int *a`, unchecked-nullable `_Atomic int *a`, and
/// tracked-descriptor stores must never certify `Safe`.
#[test]
fn pointer_freed_nullable_and_descriptor_atomic_stores_stay_non_safe() {
    if !clang_available() {
        return;
    }
    // Pointer-valued `_Atomic` store of a formal pointer: refused fail-closed.
    let formal_ptr = g_function("void w(_Atomic(void *) *a, void *p) { *a = p; }", "w");
    assert!(!formal_ptr.safe(), "{formal_ptr:?}");
    assert!(formal_ptr.unknown(), "{formal_ptr:?}");

    // Pointer-valued `_Atomic` store of a tracked/owned pointer: refused fail-closed.
    let tracked_ptr = g_function(
        "void w(_Atomic(void *) *a) { void *p = q_alloc(); *a = p; }",
        "w",
    );
    assert!(!tracked_ptr.safe(), "{tracked_ptr:?}");

    // Storing through a freed `_Atomic int *a`: must not certify `Safe`.
    let freed = g_function(
        "void w(int v) { _Atomic int *a = q_alloc(); q_free(a); *a = v; }",
        "w",
    );
    assert!(!freed.safe(), "{freed:?}");

    // Storing through an unchecked nullable `_Atomic int *a` (nullable allocator).
    let unchecked_nullable_alloc = g_function(
        "void w(int v) { _Atomic int *a = q_maybe_alloc(); *a = v; q_nullable_free(a); }",
        "w",
    );
    assert!(
        !unchecked_nullable_alloc.safe(),
        "{unchecked_nullable_alloc:?}"
    );

    // Storing through a known-null branch of a nullable allocation.
    let null_branch = g_function(
        "void w(int v) { _Atomic int *a = q_maybe_alloc(); if (!a) { *a = v; } else { q_free(a); } }",
        "w",
    );
    assert!(!null_branch.safe(), "{null_branch:?}");

    // Storing a tracked descriptor into `_Atomic int *a`: refused fail-closed.
    let descriptor_store = g_function(
        "void w(_Atomic int *a) { int fd = k_open(\"x\"); *a = fd; k_close(fd); }",
        "w",
    );
    assert!(!descriptor_store.safe(), "{descriptor_store:?}");
}

/// Non-atomic pointer out-parameter checks remain completely unchanged.
#[test]
fn non_atomic_pointer_out_parameter_check_is_unchanged() {
    if !clang_available() {
        return;
    }
    let run = g_function("void w(void **a, void *p) { *a = p; }", "w");
    assert!(
        run.unknown() && run.refused("store through `*a` without an out-parameter contract"),
        "{run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/atomic_formal_value_store.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "atomic_formal_value_store",
        "w",
        "atomic_formal_value_store",
        &{
            let sources = clang_gap::contract_sources();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "scalar_atomic_formal_value_stores_are_safe",
                scalar_atomic_formal_value_stores_are_safe as fn(),
            ),
            (
                "pointer_freed_nullable_and_descriptor_atomic_stores_stay_non_safe",
                pointer_freed_nullable_and_descriptor_atomic_stores_stay_non_safe as fn(),
            ),
            (
                "non_atomic_pointer_out_parameter_check_is_unchanged",
                non_atomic_pointer_out_parameter_check_is_unchanged as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/atomic_formal_value_store.verdicts.lock"
    ));
}
