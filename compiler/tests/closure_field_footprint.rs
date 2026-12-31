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

//! Card `W48-QR-CLOSURE-ROUTES`: closures lowered on the field-footprint route
//! (`source.bitfield-concurrency.v1`).
//!
//! A closure at `spawn` with `|write OBJECT.FIELD [as NAME]| -> unit effects { mut } { write BINDER; return; }`
//! lowers identically to its hand-written named-worker twin, producing the
//! exact same `FootprintProgram` and `DisjointFootprintsV1` certificate, while
//! overlapping bit-field writes, unknown objects/fields, unlisted outer fields,
//! non-spawn closures, nested-spawn closures, and unsupported closure shapes
//! are refused fail-closed.

use qcore_compiler::{
    BitfieldTaskAssumption, CheckedSourceModule, CompileOptions, CompiledModule, FileDiagnostic,
    SourceExecutionProfile, SourceFile, compile_files,
};
use qcore_frontend::frontend::SemanticPass;

const ADJACENT_TWIN: &str = include_str!("fixtures/bitfield_concurrency/adjacent.qr");
const ADDRESSABLE_TWIN: &str = include_str!("fixtures/bitfield_concurrency/addressable.qr");
const DISTINCT_UNITS_TWIN: &str = include_str!("fixtures/bitfield_concurrency/distinct_units.qr");

const ADDRESSABLE_CLOSURES: &str = "#import std.concurrency;
concurrency checked;

type Pair {
    left: field<0, 4>,
    right: field<4, 4>
}

fn main() -> unit effects { spawn, join, mut } {
    let pair = Pair;
    thread scope workers {
        let left = spawn workers |write pair.left| -> unit effects { mut } {
            write left;
            return;
        }?;
        let right = spawn workers |write pair.right| -> unit effects { mut } {
            write right;
            return;
        }?;
        let left_done = join move left?;
        let right_done = join move right?;
    }
    return;
}
";

const ADDRESSABLE_CLOSURES_RENAMED_BINDERS: &str = "#import std.concurrency;
concurrency checked;

type Pair {
    left: field<0, 4>,
    right: field<4, 4>
}

fn main() -> unit effects { spawn, join, mut } {
    let pair = Pair;
    thread scope workers {
        let left = spawn workers |write pair.left as lhs| -> unit effects { mut } {
            write lhs;
            return;
        }?;
        let right = spawn workers |write pair.right as rhs| -> unit effects { mut } {
            write rhs;
            return;
        }?;
        let left_done = join move left?;
        let right_done = join move right?;
    }
    return;
}
";

const DISTINCT_UNITS_CLOSURES: &str = "#import std.concurrency;
concurrency checked;

type Flags {
    left: bits<0, 0, 3, 0, 4>,
    right: bits<1, 0, 5, 4, 4>
}

fn main() -> unit effects { spawn, join, mut } {
    let flags = Flags;
    thread scope workers {
        let left = spawn workers |write flags.left| -> unit effects { mut } {
            write left;
            return;
        }?;
        let right = spawn workers |write flags.right| -> unit effects { mut } {
            write right;
            return;
        }?;
        let left_done = join move left?;
        let right_done = join move right?;
    }
    return;
}
";

const ADJACENT_CLOSURES: &str = "#import std.concurrency;
concurrency checked;

type Flags {
    left: bits<0, 0, 3, 0, 4>,
    right: bits<0, 3, 5, 0, 4>
}

fn main() -> unit effects { spawn, join, mut } {
    let flags = Flags;
    thread scope workers {
        let left = spawn workers |write flags.left| -> unit effects { mut } {
            write left;
            return;
        }?;
        let right = spawn workers |write flags.right| -> unit effects { mut } {
            write right;
            return;
        }?;
        let left_done = join move left?;
        let right_done = join move right?;
    }
    return;
}
";

fn compile(source: &str) -> Result<qcore_compiler::CompiledModule, Vec<FileDiagnostic>> {
    compile_files(
        &[SourceFile::new("closure_field_footprint.qr", source)],
        &CompileOptions::default(),
    )
}

fn checked_bitfield(source: &str) -> CompiledModule {
    let module = compile(source)
        .unwrap_or_else(|diagnostics| panic!("expected acceptance, got {diagnostics:#?}"));
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::BitfieldConcurrencyV1
    );
    assert!(module.c_source.is_none());
    module
}

fn assert_twin_certificates(label: &str, closure_source: &str, twin_source: &str) {
    let lifted_module = checked_bitfield(closure_source);
    let twin_module = checked_bitfield(twin_source);
    let CheckedSourceModule::BitfieldTasks(lifted) = &lifted_module.checked else {
        panic!("{label}: expected CheckedSourceModule::BitfieldTasks for closure");
    };
    let CheckedSourceModule::BitfieldTasks(twin) = &twin_module.checked else {
        panic!("{label}: expected CheckedSourceModule::BitfieldTasks for twin");
    };
    assert_eq!(
        lifted.lowered.program, twin.lowered.program,
        "{label}: lowered FootprintProgram must be identical to named-worker twin"
    );
    assert_eq!(
        lifted.certificate, twin.certificate,
        "{label}: DisjointFootprintsV1 certificate must be identical to named-worker twin"
    );
    assert_eq!(
        lifted.assumptions,
        std::collections::BTreeSet::from([BitfieldTaskAssumption::SpawnAndJoinSucceed]),
        "{label}: assumptions must match"
    );
    assert_eq!(lifted.assumptions, twin.assumptions);
    let lifted_places: Vec<(&str, &str)> = lifted
        .lowered
        .writes
        .iter()
        .map(|w| (w.object.as_str(), w.field.as_str()))
        .collect();
    let twin_places: Vec<(&str, &str)> = twin
        .lowered
        .writes
        .iter()
        .map(|w| (w.object.as_str(), w.field.as_str()))
        .collect();
    assert_eq!(
        lifted_places, twin_places,
        "{label}: captured (object, field) sequence must match twin"
    );
}

#[test]
fn disjoint_addressable_fields_via_closures_match_named_worker_twin() {
    assert_twin_certificates("addressable", ADDRESSABLE_CLOSURES, ADDRESSABLE_TWIN);
    assert_twin_certificates(
        "addressable_renamed_binders",
        ADDRESSABLE_CLOSURES_RENAMED_BINDERS,
        ADDRESSABLE_TWIN,
    );
}

#[test]
fn distinct_bitfield_units_via_closures_match_named_worker_twin() {
    assert_twin_certificates(
        "distinct_units",
        DISTINCT_UNITS_CLOSURES,
        DISTINCT_UNITS_TWIN,
    );
}

#[test]
fn mixed_named_worker_and_closure_match_named_worker_twin() {
    let mixed = "#import std.concurrency;
concurrency checked;

type Pair {
    left: field<0, 4>,
    right: field<4, 4>
}

fn writer(value: i32) -> unit effects { mut } {
    write value;
    return;
}

fn main() -> unit effects { spawn, join, mut } {
    let pair = Pair;
    thread scope workers {
        let left = spawn workers writer(write pair.left)?;
        let right = spawn workers |write pair.right| -> unit effects { mut } {
            write right;
            return;
        }?;
        let left_done = join move left?;
        let right_done = join move right?;
    }
    return;
}
";
    assert_twin_certificates("mixed", mixed, ADDRESSABLE_TWIN);
}

#[test]
fn overlapping_bitfield_writes_via_closures_refuse_identically_to_named_twin() {
    let closure_errors = compile(ADJACENT_CLOSURES).expect_err("shared bit-field unit must refuse");
    let twin_errors = compile(ADJACENT_TWIN).expect_err("named twin must refuse");
    assert_eq!(closure_errors.len(), 1);
    assert_eq!(twin_errors.len(), 1);
    assert_eq!(closure_errors[0].code, "Q661");
    assert_eq!(closure_errors[0].code, twin_errors[0].code);
    assert_eq!(closure_errors[0].pass, SemanticPass::Concurrency);
    assert_eq!(closure_errors[0].pass, twin_errors[0].pass);
    assert_eq!(closure_errors[0].message, twin_errors[0].message);
    assert!(closure_errors[0].message.contains("SharedBitfieldUnit"));

    let reversed = ADJACENT_CLOSURES
        .replace("write flags.left", "write flags.__swap")
        .replace("write flags.right", "write flags.left")
        .replace("write flags.__swap", "write flags.right")
        .replace("write left;", "write __swap;")
        .replace("write right;", "write left;")
        .replace("write __swap;", "write right;");
    let reversed_errors = compile(&reversed).expect_err("refusal must be symmetric");
    assert_eq!(reversed_errors[0].code, "Q661");
    assert_eq!(reversed_errors[0].message, twin_errors[0].message);
}

#[test]
fn closure_with_unknown_object_or_unknown_field_refuses_fail_closed() {
    let unknown_object = ADDRESSABLE_CLOSURES.replace("write pair.right", "write other.right");
    let errors = compile(&unknown_object).expect_err("unknown object must refuse");
    assert_eq!(errors[0].code, "Q013");

    let unknown_field_closure =
        ADDRESSABLE_CLOSURES.replace("write pair.right", "write pair.missing");
    let unknown_field_closure = unknown_field_closure.replace("write right;", "write missing;");
    let unknown_field_twin = ADDRESSABLE_TWIN.replace("write pair.right", "write pair.missing");
    let closure_errors = compile(&unknown_field_closure).expect_err("unknown field must refuse");
    let twin_errors = compile(&unknown_field_twin).expect_err("named twin must refuse");
    assert_eq!(closure_errors[0].code, "Q600");
    assert_eq!(closure_errors[0].code, twin_errors[0].code);
    assert_eq!(closure_errors[0].message, twin_errors[0].message);
}

#[test]
fn closure_referencing_unlisted_outer_field_or_variable_refuses_fail_closed() {
    // Referencing the outer `pair` (uncaptured) in the closure body refuses at Q013.
    let uncaptured_outer = ADDRESSABLE_CLOSURES.replace("write right;", "write pair;");
    let errors = compile(&uncaptured_outer).expect_err("uncaptured outer name must refuse");
    assert_eq!(errors[0].code, "Q013");
    assert!(
        errors[0]
            .message
            .contains("belongs to the scope enclosing this closure"),
        "{errors:#?}"
    );

    // Referencing another field name not in the closure's capture list refuses at Q013.
    let unlisted_field_name = ADDRESSABLE_CLOSURES.replace("write right;", "write left;");
    let errors = compile(&unlisted_field_name).expect_err("unlisted binder name must refuse");
    assert_eq!(errors[0].code, "Q013");
}

#[test]
fn non_spawn_closure_on_field_footprint_route_refuses_fail_closed() {
    let stored = "#import std.concurrency;
concurrency checked;

type Pair {
    left: field<0, 4>,
    right: field<4, 4>
}

fn main() -> unit effects { spawn, join, mut } {
    let pair = Pair;
    let c = |write pair.left| -> unit effects { mut } {
        write left;
        return;
    };
    return;
}
";
    let errors = compile(stored).expect_err("non-spawn closure must refuse");
    assert_eq!(errors[0].code, "Q038");
    assert!(
        errors[0].message.contains("W48-QR-CLOSURE-VALUES"),
        "{errors:#?}"
    );

    let passed = "#import std.concurrency;
concurrency checked;

type Pair {
    left: field<0, 4>,
    right: field<4, 4>
}

fn writer(value: i32) -> unit effects { mut } {
    write value;
    return;
}

fn main() -> unit effects { spawn, join, mut } {
    let pair = Pair;
    thread scope workers {
        let left = spawn workers writer(|write pair.left| -> unit effects { mut } {
            write left;
            return;
        })?;
        let left_done = join move left?;
    }
    return;
}
";
    let errors = compile(passed).expect_err("closure passed to named worker must refuse");
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("W48-QR-CLOSURE-VALUES")),
        "{errors:#?}"
    );
}

#[test]
fn nested_spawn_closure_refuses_fail_closed() {
    // Nested spawn targeting the outer scope: uncaptured scope `workers` -> Q013.
    let nested_outer_scope = "#import std.concurrency;
concurrency checked;

type Pair {
    left: field<0, 4>,
    right: field<4, 4>
}

fn main() -> unit effects { spawn, join, mut } {
    let pair = Pair;
    thread scope workers {
        let left = spawn workers |write pair.left| -> unit effects { mut } {
            let inner = spawn workers |write left| -> unit effects { mut } {
                write left;
                return;
            }?;
            let inner_done = join move inner?;
            return;
        }?;
        let right = spawn workers |write pair.right| -> unit effects { mut } {
            write right;
            return;
        }?;
        let left_done = join move left?;
        let right_done = join move right?;
    }
    return;
}
";
    let errors = compile(nested_outer_scope).expect_err("nested spawn must refuse");
    assert_eq!(errors[0].code, "Q013");

    // Nested spawn inside its own inner thread scope -> Q600 fail-closed.
    let nested_inner_scope = "#import std.concurrency;
concurrency checked;

type Pair {
    left: field<0, 4>,
    right: field<4, 4>
}

fn main() -> unit effects { spawn, join, mut } {
    let pair = Pair;
    thread scope workers {
        let left = spawn workers |write pair.left| -> unit effects { mut } {
            thread scope inner_scope {
                let inner = spawn inner_scope |write left| -> unit effects { mut } {
                    write left;
                    return;
                }?;
                let inner_done = join move inner?;
            }
            return;
        }?;
        let right = spawn workers |write pair.right| -> unit effects { mut } {
            write right;
            return;
        }?;
        let left_done = join move left?;
        let right_done = join move right?;
    }
    return;
}
";
    let errors = compile(nested_inner_scope).expect_err("nested spawn in inner scope must refuse");
    assert_eq!(errors[0].code, "Q600");
}

#[test]
fn unsupported_closure_shapes_on_field_footprint_route_refuse_fail_closed() {
    // Missing `effects { mut }` on closure.
    let no_effects = ADDRESSABLE_CLOSURES.replacen(" effects { mut }", "", 1);
    let errors = compile(&no_effects).expect_err("missing effects { mut } must refuse");
    assert_eq!(errors[0].code, "Q600");
    assert!(errors[0].message.contains("effects { mut }"), "{errors:#?}");

    // Non-unit return type on closure.
    let wrong_return = ADDRESSABLE_CLOSURES.replacen("-> unit", "-> i32", 1);
    let errors = compile(&wrong_return).expect_err("non-unit return must refuse");
    assert_eq!(errors[0].code, "Q600");

    // Two write captures on one closure.
    let two_captures = ADDRESSABLE_CLOSURES.replacen(
        "|write pair.left|",
        "|write pair.left, write pair.right|",
        1,
    );
    let errors = compile(&two_captures).expect_err("two captures must refuse");
    assert_eq!(errors[0].code, "Q600");
    assert!(
        errors[0]
            .message
            .contains("exactly one `write OBJECT.FIELD` capture"),
        "{errors:#?}"
    );

    // Non-write body on closure.
    let missing_write = ADDRESSABLE_CLOSURES.replacen("            write left;\n", "", 1);
    let errors = compile(&missing_write).expect_err("non-write body must refuse");
    assert_eq!(errors[0].code, "Q600");
    assert!(
        errors[0].message.contains("exactly `write PARAM; return;`"),
        "{errors:#?}"
    );
}
