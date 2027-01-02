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

//! Card NULL-LOOKUP-SOURCE-DEPENDENCY: fail-closed source dependency controls
//! for null-dereference rows resting on declared allocator or lookup contracts.
//!
//! Negative controls verify that removing a declared non-null allocator or
//! lookup contract, weakening it to `nullable`, or invoking a relative
//! non-null lookup on an unproved (nullable) base revokes `Safe` on an
//! unguarded dereference. Positive controls verify that an explicit non-null
//! contract (with a proved non-null base for derived lookups) or an explicit
//! `if (!p)` guard certifies `Safe`.
//!
//! All C fixtures use `__SIZE_TYPE__` at `usize` contract positions and avoid
//! LP64-only types (`long`, `unsigned long`, `typedef enum`) so they read
//! identically on Linux (LP64) and Windows (LLP64).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, analyze_null_c11};
use qcore_contract::bounds_contract::BoundsContracts;
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

// Use `__SIZE_TYPE__` at `usize` contract positions so the fixture reads the
// same on Windows LLP64 as on Linux LP64.
const DECLARATIONS: &str = "\
struct item { int val; struct item *next; };
struct store { struct item *head; unsigned int count; };
struct item *alloc_item(__SIZE_TYPE__ n);
struct store *alloc_store(__SIZE_TYPE__ n);
struct item *lookup_item(struct store *s, int key);
";

const ALLOC_NONNULL_CONTRACT: &str = "module contract;
extern fn alloc_item(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};
";

const ALLOC_NULLABLE_CONTRACT: &str = "module contract;
extern fn alloc_item(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
";

const LOOKUP_NONNULL_CONTRACT: &str = "module contract;
extern fn lookup_item(s: ptr<mut, u8>, key: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_borrowed_from(s, nonnull);
};
";

const LOOKUP_NULLABLE_CONTRACT: &str = "module contract;
extern fn lookup_item(s: ptr<mut, u8>, key: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_borrowed_from(s, nullable);
};
";

const NULLABLE_BASE_AND_NONNULL_LOOKUP_CONTRACT: &str = "module contract;
extern fn alloc_store(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
extern fn lookup_item(s: ptr<mut, u8>, key: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_borrowed_from(s, nonnull);
};
";

fn load_contracts(source: Option<&str>) -> ResourceContracts {
    match source {
        Some(text) => load_resource_contract_sources(&BTreeMap::from([(
            "null_lookup_source_dependency.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("the fixture resource contracts load"),
        None => ResourceContracts::default(),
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
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

fn subject(source: &str, contracts: Option<&str>) -> NullFunctionRow {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    analyze_null_c11(
        &unit,
        &["subject".to_owned()],
        &load_contracts(contracts),
        &BoundsContracts::default(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
    .functions
    .remove(0)
}

/// Positive control: an explicit non-null allocator contract
/// (`resource_return_owned(nonnull)`) certifies an unguarded dereference `Safe`
/// and records the declared non-null assumption.
#[test]
fn declared_nonnull_allocator_certifies_unguarded_deref_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(__SIZE_TYPE__ n) {\n\
         struct item *p = alloc_item(n);\n\
         return p->val;\n\
         }",
        Some(ALLOC_NONNULL_CONTRACT),
    );
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert!(
        row.checks
            .iter()
            .any(|c| c.proofs.contains(&"result:declared:alloc_item".to_owned())),
        "{row:#?}"
    );
    assert!(
        row.assumptions
            .iter()
            .any(|a| a.starts_with("declared:alloc_item:")),
        "{row:#?}"
    );
}

/// Negative control: removing the declared non-null allocator contract causes
/// the same unguarded dereference to fail closed as `Unknown` (never `Safe`).
#[test]
fn absent_allocator_contract_fails_closed_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(__SIZE_TYPE__ n) {\n\
         struct item *p = alloc_item(n);\n\
         return p->val;\n\
         }",
        None,
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks
            .iter()
            .any(|c| c.sources.contains(&"uncontracted-result:alloc_item".to_owned())),
        "{row:#?}"
    );
}

/// Negative control: weakening the declared non-null allocator contract to
/// `nullable` causes an unguarded dereference to become non-`Safe` (`Unsafe`).
#[test]
fn weakened_nullable_allocator_contract_fails_closed_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(__SIZE_TYPE__ n) {\n\
         struct item *p = alloc_item(n);\n\
         return p->val;\n\
         }",
        Some(ALLOC_NULLABLE_CONTRACT),
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unsafe", "{row:#?}");
    assert!(
        row.triage.iter().any(|t| t.status == "finding"),
        "{row:#?}"
    );
    assert!(
        row.checks
            .iter()
            .any(|c| c.sources.contains(&"allocation:alloc_item".to_owned())),
        "{row:#?}"
    );
}

/// Positive control: an explicit non-null lookup contract
/// (`resource_return_borrowed_from(s, nonnull)`) with a proved non-null base
/// certifies an unguarded dereference `Safe`.
#[test]
fn declared_nonnull_lookup_with_nonnull_base_certifies_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s, int key) {\n\
         if (!s) return 0;\n\
         struct item *p = lookup_item(s, key);\n\
         return p->val;\n\
         }",
        Some(LOOKUP_NONNULL_CONTRACT),
    );
    assert_eq!(row.verdict, "Safe", "{row:#?}");
}

/// Negative control: removing the declared non-null lookup contract causes the
/// unguarded dereference to fail closed as `Unknown` (never `Safe`).
#[test]
fn absent_lookup_contract_fails_closed_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s, int key) {\n\
         if (!s) return 0;\n\
         struct item *p = lookup_item(s, key);\n\
         return p->val;\n\
         }",
        None,
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks
            .iter()
            .any(|c| c.sources.contains(&"uncontracted-result:lookup_item".to_owned())),
        "{row:#?}"
    );
}

/// Negative control: weakening the declared non-null lookup contract to
/// `nullable` causes an unguarded dereference over free state to become
/// non-`Safe` (`Unsafe`).
#[test]
fn weakened_nullable_lookup_contract_fails_closed_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s, int key) {\n\
         if (!s) return 0;\n\
         struct item *p = lookup_item(s, key);\n\
         return p->val;\n\
         }",
        Some(LOOKUP_NULLABLE_CONTRACT),
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unsafe", "{row:#?}");
    assert!(
        row.triage.iter().any(|t| t.status == "finding"),
        "{row:#?}"
    );
    assert!(
        row.checks
            .iter()
            .any(|c| c.sources.contains(&"lookup:lookup_item".to_owned())),
        "{row:#?}"
    );
}

/// Negative control: weakening the lookup contract to `nullable` under a
/// correlated state guard (`if (s->count > 0)`) without `if (!p)` refuses the
/// witness under rule 39 and stays fail-closed `Unknown` (never `Safe`).
#[test]
fn weakened_nullable_lookup_under_correlated_guard_stays_unknown() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s, int key) {\n\
         if (!s) return 0;\n\
         if (s->count > 0) {\n\
             struct item *p = lookup_item(s, key);\n\
             return p->val;\n\
         }\n\
         return 0;\n\
         }",
        Some(LOOKUP_NULLABLE_CONTRACT),
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.triage.iter().any(|t| t.status == "unresolved"),
        "{row:#?}"
    );
}

/// Negative control: a relative non-null lookup contract
/// (`resource_return_borrowed_from(s, nonnull)`) called on an unguarded
/// nullable base stays non-`Safe`.
#[test]
fn nonnull_lookup_on_nullable_base_fails_closed_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(int key) {\n\
         struct store *s = alloc_store(sizeof(struct store));\n\
         struct item *p = lookup_item(s, key);\n\
         return p->val;\n\
         }",
        Some(NULLABLE_BASE_AND_NONNULL_LOOKUP_CONTRACT),
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
}

/// Positive control: an explicit `if (!p)` guard certifies `Safe` even when
/// the allocator contract is absent or weakened to `nullable`.
#[test]
fn explicit_null_guard_on_allocator_certifies_safe_without_nonnull_contract() {
    if !clang_available() {
        return;
    }
    let guarded = "int subject(__SIZE_TYPE__ n) {\n\
                   struct item *p = alloc_item(n);\n\
                   if (!p) return 0;\n\
                   return p->val;\n\
                   }";
    let absent = subject(guarded, None);
    assert_eq!(absent.verdict, "Safe", "{absent:#?}");

    let nullable = subject(guarded, Some(ALLOC_NULLABLE_CONTRACT));
    assert_eq!(nullable.verdict, "Safe", "{nullable:#?}");
}

/// Positive control: an explicit `if (!p)` guard certifies `Safe` even when
/// the lookup contract is absent or weakened to `nullable`.
#[test]
fn explicit_null_guard_on_lookup_certifies_safe_without_nonnull_contract() {
    if !clang_available() {
        return;
    }
    let guarded = "int subject(struct store *s, int key) {\n\
                   if (!s) return 0;\n\
                   struct item *p = lookup_item(s, key);\n\
                   if (!p) return 0;\n\
                   return p->val;\n\
                   }";
    let absent = subject(guarded, None);
    assert_eq!(absent.verdict, "Safe", "{absent:#?}");

    let nullable = subject(guarded, Some(LOOKUP_NULLABLE_CONTRACT));
    assert_eq!(nullable.verdict, "Safe", "{nullable:#?}");
}
