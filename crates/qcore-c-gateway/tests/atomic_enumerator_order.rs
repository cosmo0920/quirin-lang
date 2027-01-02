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

//! Card CG19-ENUMERATOR-ORDER-UNEVALUATED-IN-G-AND-T: standard C11
//! `memory_order_*` enumerators evaluate consistently in routes G and T while
//! keeping `memory_order_consume`, invalid operation/order combinations,
//! unknown enumerators, and runtime variable orders refused fail-closed.
//!
//! LLP64-safe: all fixtures use `<stdatomic.h>` and `clang_gap::DECLARATIONS`
//! (`__SIZE_TYPE__`, no plain `long`, no `typedef enum` at contract positions),
//! with one function per `source` string.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::*;

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

const STDATOMIC: &str = "#include <stdatomic.h>\n";

fn ga(source: &str) -> G {
    g(&format!("{STDATOMIC}{source}"))
}

fn ta(source: &str) -> String {
    t_refusal(&format!("{STDATOMIC}{source}"))
}

/// Positive controls: valid `*_explicit` load and store forms with standard C11
/// `memory_order_*` enumerators route cleanly in Route G and produce `Safe`
/// verdicts whose certificates recheck (`clang_gap::g` rechecks every `Safe`
/// certificate).
#[test]
fn g_routes_standard_memory_order_enumerators() {
    if !clang_atomic_ast_available() {
        return;
    }
    for source in [
        "int subject(atomic_int *p) { return atomic_load_explicit(p, memory_order_acquire); }",
        "int subject(atomic_int *p) { return atomic_load_explicit(p, memory_order_relaxed); }",
        "void subject(atomic_int *p) { atomic_store_explicit(p, 1, memory_order_release); }",
        "void subject(atomic_int *p) { atomic_store_explicit(p, 1, memory_order_seq_cst); }",
    ] {
        let run = ga(source);
        assert!(run.safe(), "{source}: {run:?}");
    }
}

/// Negative fail-closed controls in Route G: `memory_order_consume`, invalid
/// operation/order pairs (release on a load, acquire on a store), runtime
/// variable order, and unknown enumerator names stay non-`Safe` (`Unknown`).
#[test]
fn g_refuses_consume_invalid_and_unevaluated_enumerator_orders() {
    if !clang_atomic_ast_available() {
        return;
    }
    let consume =
        ga("int subject(atomic_int *p) { return atomic_load_explicit(p, memory_order_consume); }");
    assert!(
        !consume.safe()
            && consume.unknown()
            && consume.refused(
                "memory_order_consume load `__c11_atomic_load` is not represented by the weak-memory model (CG28)"
            ),
        "{consume:?}"
    );

    let release_load =
        ga("int subject(atomic_int *p) { return atomic_load_explicit(p, memory_order_release); }");
    assert!(
        !release_load.safe()
            && release_load.unknown()
            && release_load.refused(
                "memory order of atomic `__c11_atomic_load` is not valid for its operation (C11 7.17.7)"
            ),
        "{release_load:?}"
    );

    let acquire_store =
        ga("void subject(atomic_int *p) { atomic_store_explicit(p, 1, memory_order_acquire); }");
    assert!(
        !acquire_store.safe()
            && acquire_store.unknown()
            && acquire_store.refused(
                "memory order of atomic `__c11_atomic_store` is not valid for its operation (C11 7.17.7)"
            ),
        "{acquire_store:?}"
    );

    let runtime_order =
        ga("int subject(atomic_int *p, int ord) { return atomic_load_explicit(p, ord); }");
    assert!(
        !runtime_order.safe()
            && runtime_order.unknown()
            && runtime_order.refused(
                "memory order of atomic `__c11_atomic_load` is not an integer constant the atomic route evaluates (CG19)"
            ),
        "{runtime_order:?}"
    );

    let unknown_enum = ga(
        "enum { custom_order = 2 }; int subject(atomic_int *p) { return atomic_load_explicit(p, custom_order); }",
    );
    assert!(
        !unknown_enum.safe()
            && unknown_enum.unknown()
            && unknown_enum.refused(
                "memory order of atomic `__c11_atomic_load` is not an integer constant the atomic route evaluates (CG19)"
            ),
        "{unknown_enum:?}"
    );
}

/// Route T evaluates the same standard `memory_order_*` enumerators and keeps
/// consume, invalid operation/order pairs, and runtime orders refused by name.
#[test]
fn t_evaluates_standard_memory_order_enumerators() {
    if !clang_atomic_ast_available() {
        return;
    }
    assert_eq!(
        ta("int subject(int *p) { return __atomic_load_n(p, memory_order_acquire); }"),
        "atomic `__atomic_load_n` is routed to the weak-memory model, which no typed-source consumer decides (CG19)"
    );
    assert_eq!(
        ta("int subject(int *p) { return __atomic_exchange_n(p, 1, memory_order_release); }"),
        "atomic `__atomic_exchange_n` is routed to the weak-memory model, which no typed-source consumer decides (CG19)"
    );
    assert_eq!(
        ta("int subject(int *p) { return __atomic_load_n(p, memory_order_consume); }"),
        "memory_order_consume load `__atomic_load_n` is not represented by the weak-memory model (CG28)"
    );
    assert_eq!(
        ta("int subject(int *p) { return __atomic_load_n(p, memory_order_release); }"),
        "memory order of atomic `__atomic_load_n` is not valid for its operation (C11 7.17.7)"
    );
    assert_eq!(
        ta("int subject(int *p, int ord) { return __atomic_load_n(p, ord); }"),
        "memory order of atomic `__atomic_load_n` is not an integer constant the atomic route evaluates (CG19)"
    );
}

/// Every case above, replayed and pinned by
/// `locks/atomic_enumerator_order.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_atomic_ast_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "atomic_enumerator_order",
        "subject",
        "atomic_enumerator_order",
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
                "g_routes_standard_memory_order_enumerators",
                g_routes_standard_memory_order_enumerators as fn(),
            ),
            (
                "g_refuses_consume_invalid_and_unevaluated_enumerator_orders",
                g_refuses_consume_invalid_and_unevaluated_enumerator_orders as fn(),
            ),
            (
                "t_evaluates_standard_memory_order_enumerators",
                t_evaluates_standard_memory_order_enumerators as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/atomic_enumerator_order.verdicts.lock"));
}
