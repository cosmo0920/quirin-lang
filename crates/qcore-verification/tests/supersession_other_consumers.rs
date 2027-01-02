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

//! Card SUPERSESSION-OTHER-CONSUMERS (contract spec §C06.6): every non-legacy
//! compiler/verification route (`source.extern-call.v1`, unchecked-linkage
//! waivers `unsafe extern fn`, `source.ffi.v1` including `#c_ffi` conflicts,
//! and `source.quant-variant.v1`) must fail closed on a callee whose contract
//! bundles conflict and name `contract-conflict`
//! (`ReasonCategory::ContractConflict`), never silently picking one bundle or
//! waiving the conflict, while a single non-conflicting declaration admits.

use std::collections::BTreeMap;

use qcore_core::scalar_types::{PointerWidth, RecordedTarget};
use qcore_schemas::reason::{ReasonCategory, ReasonSubject};
use qcore_verification::driver::{
    CompileOptions, SourceFile, compile_files_with_registry_for_target,
};
use qcore_verifier_host::VerifierRegistry;

fn host_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: if cfg!(target_pointer_width = "64") {
            PointerWidth::W64
        } else {
            PointerWidth::W32
        },
        triple: "x86_64-unknown-linux-gnu".into(),
        compiler: "clang".into(),
    }
}

fn compile_with_bundles(
    source_path: &str,
    source: &str,
    bundles: BTreeMap<String, String>,
) -> Result<
    qcore_verification::driver::CompiledModule,
    Vec<qcore_verification::driver::FileDiagnostic>,
> {
    let options = CompileOptions {
        extern_contracts: Some(bundles),
        ..CompileOptions::default()
    };
    let target = host_target();
    compile_files_with_registry_for_target(
        &[SourceFile::new(source_path, source)],
        &options,
        &VerifierRegistry::default(),
        Some(&target),
    )
}

fn assert_contract_conflict_diagnostic(
    errors: &[qcore_verification::driver::FileDiagnostic],
    expected_code: &str,
    callee: &str,
    context: &str,
) {
    let matching = errors
        .iter()
        .find(|d| {
            d.code == expected_code
                && d.message.contains(callee)
                && d.message.contains("contract-conflict")
        })
        .unwrap_or_else(|| {
            panic!("{context}: expected {expected_code} naming `{callee}` and `contract-conflict`, got {errors:?}")
        });
    let category = ReasonCategory::classify(&matching.message)
        .unwrap_or_else(|_| panic!("{context}: message did not classify: {}", matching.message));
    assert_eq!(category, ReasonCategory::ContractConflict, "{context}");
    assert_eq!(category.subject(), ReasonSubject::Analyser, "{context}");
    assert!(!category.may_support_unsafe(), "{context}");
    assert!(!category.is_human_resolvable(), "{context}");
}

#[test]
fn checked_extern_call_route_names_contract_conflict_on_conflicting_bundles() {
    let source = "\
#import std.extern;

extern fn demo_scale(value: i32, factor: i32) -> i32;

fn main() -> unit effects { io } {
    let scaled = demo_scale(3, 4) succeeds 12;
    return;
}
";

    let bundle_a = "\
module contract;

extern fn demo_scale(value: i32, factor: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(factor);
    ensures normal resource_return_none();
};
";

    let bundle_b = "\
module contract;

extern fn demo_scale(value: i32, factor: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(factor);
    ensures normal resource_return_none();
};
";

    // Single bundle admits cleanly.
    compile_with_bundles(
        "main.qr",
        source,
        BTreeMap::from([("a/demo.qv".to_owned(), bundle_a.to_owned())]),
    )
    .expect("single non-conflicting bundle admits on source.extern-call.v1");

    // Two unstamped bundles conflict -> Q023 naming contract-conflict.
    let errors = compile_with_bundles(
        "main.qr",
        source,
        BTreeMap::from([
            ("a/demo.qv".to_owned(), bundle_a.to_owned()),
            ("b/demo.qv".to_owned(), bundle_b.to_owned()),
        ]),
    )
    .expect_err("conflicting bundles must fail closed on source.extern-call.v1");
    assert_contract_conflict_diagnostic(&errors, "Q023", "demo_scale", "source.extern-call.v1");
}

#[test]
fn unchecked_extern_waiver_cannot_bypass_a_contract_conflict() {
    let source = "\
#import std.extern;
#import std.extern.unsafe;

unsafe extern fn demo_waive(value: i32) -> i32;

fn main() -> unit effects { io } {
    let out = demo_waive(7) succeeds 7;
    return;
}
";

    let bundle_a = "\
module contract;

extern fn demo_waive(value: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_return_none();
};
";

    let bundle_b = "\
module contract;

extern fn demo_waive(value: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_return_none();
};
";

    let errors = compile_with_bundles(
        "waive.qr",
        source,
        BTreeMap::from([
            ("a/demo.qv".to_owned(), bundle_a.to_owned()),
            ("b/demo.qv".to_owned(), bundle_b.to_owned()),
        ]),
    )
    .expect_err("unsafe extern fn waiver must not bypass a contract conflict");
    assert_contract_conflict_diagnostic(&errors, "Q034", "demo_waive", "unsafe extern fn waiver");
}

#[test]
fn ffi_route_names_contract_conflict_for_ordinary_and_marked_c_ffi_conflicts() {
    let source = "\
#import std.ffi.unsafe;
#import std.extern;

extern fn demo_add(value: i32, factor: i32) -> i32;

fn main() -> unit {
    let sum = demo_add(1, 2) succeeds 3;
    return;
}
";

    let ordinary = "\
module contract;

extern fn demo_add(value: i32, factor: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(factor);
    ensures normal resource_return_none();
};
";

    let marked_c_ffi = "\
module contract;

[| quant #c_ffi |]
extern fn demo_add(value: i32, factor: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(factor);
    ensures normal resource_return_none();
};
";

    // Ordinary vs ordinary conflict.
    let errors = compile_with_bundles(
        "ffi_main.qr",
        source,
        BTreeMap::from([
            ("a/demo.qv".to_owned(), ordinary.to_owned()),
            ("b/demo.qv".to_owned(), ordinary.to_owned()),
        ]),
    )
    .expect_err("conflicting ordinary bundles must fail closed on source.ffi.v1");
    assert_contract_conflict_diagnostic(
        &errors,
        "Q023",
        "demo_add",
        "source.ffi.v1 ordinary conflict",
    );

    // Marked `#c_ffi` vs ordinary conflict must also fail closed (never admit
    // the `#c_ffi` declaration from raw pre-supersession sources).
    let errors = compile_with_bundles(
        "ffi_main.qr",
        source,
        BTreeMap::from([
            ("a/demo.qv".to_owned(), marked_c_ffi.to_owned()),
            ("b/demo.qv".to_owned(), ordinary.to_owned()),
        ]),
    )
    .expect_err("conflicting #c_ffi vs ordinary bundles must fail closed on source.ffi.v1");
    assert!(
        errors.iter().any(|d| d.code == "Q023"
            && d.message.contains("demo_add")
            && (d.message.contains("contract-conflict")
                || d.message.contains("duplicate declaration"))),
        "source.ffi.v1 #c_ffi conflict must fail closed with Q023: {errors:?}"
    );
}

#[test]
fn quant_variant_route_names_contract_conflict_on_conflicting_relational_bundles() {
    let source = "\
module library;
#import std.extern;

quant variant TakeResult(p) {
    Taken carries none;
    Retained(code: i32) carries custody(p);
}

extern fn take(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));
    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));
    ensures normal resource_return_none();
    quant variant on_return(eq, 0) TakeResult::Taken;
    quant variant on_return(ne, 0) TakeResult::Retained;
};

fn run(p: own<Buffer>, other: own<Buffer>) -> i32 {
    let alias = p;
    let receipt = take(p);
    let packed = move receipt;
    drop other;
    return finish(alias, move packed);
}

fn finish(p: ptr<mut, u8>, result: quant variant TakeResult(p)) -> i32 {
    match result {
        TakeResult::Taken => { return 0; }
        TakeResult::Retained { code: rc } => { drop p; return rc; }
    }
}
";

    let bundle_a = "\
module contract;

extern fn take(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));
    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));
    ensures normal resource_return_none();
};
";

    let bundle_b = "\
module contract;

extern fn take(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(eq, 0, resource_owned(p, nonnull));
    ensures normal resource_on_return(ne, 0, resource_consumed(p, nonnull));
    ensures normal resource_return_none();
};
";

    // Single bundle admits cleanly.
    compile_with_bundles(
        "delayed.qr",
        source,
        BTreeMap::from([("a/take.qv".to_owned(), bundle_a.to_owned())]),
    )
    .expect("single relational bundle admits on source.quant-variant.v1");

    // Conflicting bundles fail closed with Q023 naming contract-conflict.
    let errors = compile_with_bundles(
        "delayed.qr",
        source,
        BTreeMap::from([
            ("a/take.qv".to_owned(), bundle_a.to_owned()),
            ("b/take.qv".to_owned(), bundle_b.to_owned()),
        ]),
    )
    .expect_err("conflicting relational bundles must fail closed on source.quant-variant.v1");
    assert_contract_conflict_diagnostic(&errors, "Q023", "take", "source.quant-variant.v1");
}
