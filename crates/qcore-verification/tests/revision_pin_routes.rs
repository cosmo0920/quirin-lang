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

//! Card W45-REVISION-PIN-ROUTES: compiler source routes (`source.extern-call.v1`,
//! `source.ffi.v1`, `source.quant-variant.v1`) do not evaluate revision pins
//! against an audited C source, so they must refuse any unevaluated pinned
//! contract fail-closed with `Q023` naming `unevaluated-pin`, while flexible
//! contracts remain admitted.

use std::collections::BTreeMap;

use qcore_core::scalar_types::{PointerWidth, RecordedTarget};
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

fn compile_with_contracts(
    source_path: &str,
    source: &str,
    contract_path: &str,
    contract: &str,
) -> Result<
    qcore_verification::driver::CompiledModule,
    Vec<qcore_verification::driver::FileDiagnostic>,
> {
    let options = CompileOptions {
        extern_contracts: Some(BTreeMap::from([(
            contract_path.to_owned(),
            contract.to_owned(),
        )])),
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

#[test]
fn source_extern_call_refuses_unevaluated_pinned_contract_and_accepts_flexible() {
    let source = "\
#import std.extern;

extern fn demo_scale(value: i32, factor: i32) -> i32;

fn main() -> unit effects { io } {
    let scaled = demo_scale(3, 4) succeeds 12;
    return;
}
";

    let pinned = "\
module contract;

extern fn demo_scale(value: i32, factor: i32) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(pinned);
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(factor);
    ensures normal resource_return_none();
};
";

    let clause_pinned = "\
module contract;

extern fn demo_scale(value: i32, factor: i32) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_revision(resource_borrowed(value), pinned);
    ensures normal resource_borrowed(factor);
    ensures normal resource_return_none();
};
";

    let flexible = "\
module contract;

extern fn demo_scale(value: i32, factor: i32) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(factor);
    ensures normal resource_return_none();
};
";

    for (label, contract) in [
        ("contract-level pinned", pinned),
        ("clause-level pinned", clause_pinned),
    ] {
        let errors = compile_with_contracts("main.qr", source, "demo.qv", contract)
            .expect_err(&format!("{label}: unevaluated pin must be refused"));
        assert!(
            errors
                .iter()
                .any(|d| d.code == "Q023" && d.message.contains("unevaluated-pin")),
            "{label}: expected Q023 unevaluated-pin diagnostic, got {errors:?}"
        );
    }

    compile_with_contracts("main.qr", source, "demo.qv", flexible)
        .expect("flexible contract is admitted on source.extern-call.v1");
}

#[test]
fn source_ffi_refuses_unevaluated_pinned_contract() {
    let source = "\
#import std.ffi.unsafe;
#import std.extern;

extern fn demo_add(value: i32, factor: i32) -> i32;

fn main() -> unit {
    let sum = demo_add(1, 2) succeeds 3;
    return;
}
";

    let pinned = "\
module contract;

extern fn demo_add(value: i32, factor: i32) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(pinned);
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(factor);
    ensures normal resource_return_none();
};
";

    let errors = compile_with_contracts("ffi_main.qr", source, "demo.qv", pinned)
        .expect_err("unevaluated pin must be refused on source.ffi.v1");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q023" && d.message.contains("unevaluated-pin")),
        "expected Q023 unevaluated-pin diagnostic on source.ffi.v1, got {errors:?}"
    );
}
