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

//! Card `CONF-14` (`CONF-SOURCE-LOOP-BOUNDS`, review row R06):
//! `source.loop-summary.v1`, the source route into `LoopBoundEvidence` and
//! `summarize_general_loop` on the sequential route (`source.exec12`).
//!
//! ```text
//! [| #summarize |]
//! for NAME in 0..BOUND { ( acquisition | drop )* }
//! ```
//!
//! A count reaches `Exact`, a fixed-width integer parameter reaches `AtMost`
//! with the type's maximum, and a nonzero-net body under a maximum is refused
//! by the model at `Q200` — the same body the exact form admits. The decision
//! is bound to `QCore.SourceLoopSummary` by
//! `crates/qcore-core/tests/vectors/source_loop_summary.vectors.json`.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use qcore_compiler::{CheckedSourceModule, CompileOptions, SourceFile, compile_files};
use qcore_core::resource_accounting::{LoopBoundEvidence, summarize_general_loop};
use qcore_core::resource_flow::{Flow, Quantity};
use qcore_core::scalar_types::ScalarType;
use qcore_core::source_loop_summary::{SummaryBound, SummaryBoundRefusal, summary_evidence};

fn compile(
    source: &str,
) -> Result<qcore_compiler::CompiledModule, Vec<qcore_compiler::FileDiagnostic>> {
    compile_files(
        &[SourceFile::new("loop_summary.qr", source)],
        &CompileOptions {
            entry: None,
            extern_contracts: None,
            native_libraries: None,
            native_library_headers: None,
        },
    )
}

fn refusal(source: &str) -> (String, String) {
    let diagnostics = compile(source)
        .map(|module| module.execution_profile)
        .expect_err("this program must be refused");
    let first = diagnostics.first().expect("a refusal names a diagnostic");
    (first.code.clone(), first.message.clone())
}

fn code(source: &str) -> String {
    refusal(source).0
}

/// An executable module whose entry is `body`.
fn entry(body: &str) -> String {
    format!("error Failure {{ Failed; }}\n\nfn main() -> i32 {{\n{body}    return 0;\n}}\n")
}

/// A library module with one helper taking `parameters`, whose body is `body`.
fn helper(parameters: &str, body: &str) -> String {
    format!(
        "module library;\n\nerror Failure {{ Failed; }}\n\nfn helper({parameters}) -> unit {{\n{body}    return;\n}}\n"
    )
}

fn sequential(
    module: &qcore_compiler::CompiledModule,
) -> &qcore_compiler::whole_program::CheckedProgram {
    match &module.checked {
        CheckedSourceModule::Sequential(checked) => checked,
        _ => panic!("the summarized loop is the sequential route's construct"),
    }
}

fn helper_flow(module: &qcore_compiler::CompiledModule) -> Flow {
    let checked = sequential(module);
    let symbol = checked.source.globals["helper"];
    checked.functions[&symbol].summary.flow.clone()
}

// --- The decision, bound to Lean. -----------------------------------------

fn decision_name(result: Result<LoopBoundEvidence, SummaryBoundRefusal>) -> &'static str {
    match result {
        Ok(LoopBoundEvidence::Exact(_)) => "exact",
        Ok(LoopBoundEvidence::AtMost(_)) => "atMost",
        Ok(other) => panic!("a source bound never establishes {other:?}"),
        Err(SummaryBoundRefusal::Negative { .. }) => "refuseNegative",
        Err(SummaryBoundRefusal::Zero) => "refuseZero",
        Err(SummaryBoundRefusal::TooLarge { .. }) => "refuseTooLarge",
        Err(SummaryBoundRefusal::NotAnInteger { .. }) => "refuseNotInteger",
        Err(SummaryBoundRefusal::TargetWidth { .. }) => "refuseTargetWidth",
    }
}

/// The class `QCore.SourceLoopSummary.ParameterClass` names for a type.
fn parameter_class(ty: ScalarType) -> &'static str {
    if !ty.is_integer() {
        "notInteger"
    } else if ty.is_target_width() {
        "targetWidth"
    } else {
        "integer"
    }
}

const EVERY_TYPE: [ScalarType; 13] = [
    ScalarType::Bool,
    ScalarType::I8,
    ScalarType::I16,
    ScalarType::I32,
    ScalarType::I64,
    ScalarType::Isize,
    ScalarType::U8,
    ScalarType::U16,
    ScalarType::U32,
    ScalarType::U64,
    ScalarType::Usize,
    ScalarType::F32,
    ScalarType::F64,
];

/// A body flow of net change `net` (unit footprint per step).
fn body_of_net(net: i128) -> Flow {
    let step = if net < 0 {
        Flow::release(Quantity::single("resources", 1), Quantity::zero())
    } else {
        Flow::acquire(
            Quantity::single("resources", 1),
            Quantity::single("allocations", 1),
        )
    };
    let mut body = Flow::zero();
    for _ in 0..net.unsigned_abs() {
        body = body.then(&step).unwrap();
    }
    body
}

#[test]
fn the_source_loop_summary_decision_matches_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_loop_summary.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceLoopSummary");
    let mut harness = file.harness();
    let counts = harness.assert_table(
        "count_decision",
        |row| decision_name(summary_evidence(SummaryBound::Count(row.int("value")))).to_owned(),
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(counts.len(), 8);
    let parameters = harness.assert_table(
        "parameter_decision",
        |row| {
            // Every type of the class decides alike, and that is the row.
            let class = row.str("class");
            let decisions = EVERY_TYPE
                .iter()
                .filter(|ty| parameter_class(**ty) == class)
                .map(|ty| decision_name(summary_evidence(SummaryBound::Parameter(*ty))))
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(decisions.len(), 1, "class {class} decides alike");
            decisions.into_iter().next().unwrap().to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(parameters.len(), 3);
    let outcomes = harness.assert_table(
        "summary_outcome",
        |row| {
            let count = row.nat("count");
            let evidence = if row.bool("exact_kind") {
                LoopBoundEvidence::Exact(count)
            } else {
                LoopBoundEvidence::AtMost(count)
            };
            match summarize_general_loop(&body_of_net(row.int("net")), evidence) {
                Ok(_) => "summarized".to_owned(),
                Err(_) => "refused".to_owned(),
            }
        },
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(outcomes.len(), 40);
    harness.finish();
}

// --- Exact, from source. --------------------------------------------------

#[test]
fn a_counted_loop_reaches_exact_evidence_and_observes_its_unrolled_twin() {
    let looped = compile(&entry(
        "    let x = qcore_acquire(1, true, Failure);\n    [| #summarize |]\n    for i in 0..1 {\n        drop x;\n    }\n",
    ))
    .expect("an exact count of one admits a body that releases an outer resource");
    let twin = compile(&entry(
        "    let x = qcore_acquire(1, true, Failure);\n    drop x;\n",
    ))
    .unwrap();
    assert!(looped.reference_observation.is_some());
    assert_eq!(looped.reference_observation, twin.reference_observation);
    assert_eq!(
        looped.c_source, twin.c_source,
        "the exact loop erases to its unrolled body"
    );
}

#[test]
fn a_constant_binding_is_a_count() {
    let module = compile(&entry(
        "    let n = 3;\n    [| #summarize |]\n    for i in 0..n { }\n",
    ))
    .expect("a constant binding is a check-time count");
    assert_eq!(module.entry.as_deref(), Some("main"));
}

#[test]
fn an_exact_body_that_acquires_and_releases_runs_once() {
    let looped = compile(&entry(
        "    [| #summarize |]\n    for i in 0..1 {\n        let y = qcore_acquire(2, true, Failure);\n        drop y;\n    }\n",
    ))
    .unwrap();
    let twin = compile(&entry(
        "    let y = qcore_acquire(2, true, Failure);\n    drop y;\n",
    ))
    .unwrap();
    assert_eq!(looped.reference_observation, twin.reference_observation);
}

#[test]
fn an_exact_count_whose_iterations_release_one_identity_is_refused() {
    // Exact(2) of a body releasing one outer resource: the summary's net is
    // -2, and the identity models refuse the second release.
    assert_eq!(
        code(&entry(
            "    let x = qcore_acquire(1, true, Failure);\n    [| #summarize |]\n    for i in 0..2 {\n        drop x;\n    }\n",
        )),
        "Q202"
    );
    // Beside an acquisition it is refused before the unrolling: such a body
    // may release only what it acquires.
    let (code, message) = refusal(&entry(
        "    let x = qcore_acquire(1, true, Failure);\n    [| #summarize |]\n    for i in 0..2 {\n        drop x;\n        let y = qcore_acquire(2, true, Failure);\n        drop y;\n    }\n",
    ));
    assert_eq!(code, "Q099", "{message}");
}

#[test]
fn counts_outside_one_through_the_ceiling_are_refused() {
    for bound in ["0", "-1", "4097"] {
        assert_eq!(
            code(&entry(&format!(
                "    [| #summarize |]\n    for i in 0..{bound} {{ }}\n"
            ))),
            "Q098",
            "bound {bound}"
        );
    }
    compile(&entry("    [| #summarize |]\n    for i in 0..4096 { }\n"))
        .expect("the ceiling itself is admitted");
}

// --- AtMost, from source. -------------------------------------------------

#[test]
fn a_parameter_bound_reaches_maximum_evidence_with_the_types_maximum() {
    let module = compile(&helper(
        "n: u8",
        "    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n        drop y;\n    }\n",
    ))
    .expect("an identity body under a maximum count is admitted");
    let flow = helper_flow(&module);
    let expected = summarize_general_loop(
        &Flow::acquire(
            Quantity::single("resources", 1),
            Quantity::single("allocations", 1),
        )
        .then(&Flow::release(
            Quantity::single("resources", 1),
            Quantity::zero(),
        ))
        .unwrap(),
        LoopBoundEvidence::AtMost(255),
    )
    .unwrap();
    assert_eq!(
        flow, expected.summary,
        "the function's flow is the model's summary"
    );
    assert!(flow.net().is_zero());
    assert_eq!(flow.total().get("allocations"), 255);
    assert_eq!(flow.peak().get("resources"), 1);
}

#[test]
fn every_fixed_width_integer_parameter_is_a_maximum() {
    for (ty, allocations) in [
        ("i8", 127_u64),
        ("u16", 65_535),
        ("i32", 2_147_483_647),
        ("u64", u64::MAX),
    ] {
        let module = compile(&helper(
            &format!("n: {ty}"),
            "    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n        drop y;\n    }\n",
        ))
        .unwrap_or_else(|error| panic!("{ty}: {error:?}"));
        assert_eq!(
            helper_flow(&module).total().get("allocations"),
            allocations,
            "{ty}"
        );
    }
}

/// The R06 separation, from source: the body `drop x;` is admitted under an
/// exact count (above) and refused under a maximum, by the model.
#[test]
fn a_nonzero_net_body_under_a_maximum_is_refused_by_the_model() {
    let (code, message) = refusal(&helper(
        "n: u8",
        "    let x = qcore_acquire(1, true, Failure);\n    [| #summarize |]\n    for i in 0..n {\n        drop x;\n    }\n",
    ));
    assert_eq!(code, "Q200");
    assert!(message.contains("summarize_general_loop"), "{message}");
    let (code, _) = refusal(&helper(
        "n: u8",
        "    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n    }\n",
    ));
    assert_eq!(
        code, "Q200",
        "a per-iteration leak is a nonzero-net maximum"
    );
}

#[test]
fn a_zero_net_body_that_is_not_the_identity_is_refused() {
    let (code, message) = refusal(&helper(
        "n: u8",
        "    let x = qcore_acquire(1, true, Failure);\n    [| #summarize |]\n    for i in 0..n {\n        drop x;\n        let y = qcore_acquire(2, true, Failure);\n    }\n",
    ));
    assert_eq!(code, "Q099");
    assert!(message.contains("custody state"), "{message}");
}

#[test]
fn a_parameter_that_counts_nothing_or_needs_a_width_is_refused() {
    for ty in ["bool", "isize", "usize"] {
        assert_eq!(
            code(&helper(
                &format!("n: {ty}"),
                "    [| #summarize |]\n    for i in 0..n { }\n"
            )),
            "Q098",
            "{ty}"
        );
    }
}

#[test]
fn a_maximum_whose_total_overflows_is_refused() {
    assert_eq!(
        code(&helper(
            "n: u64",
            "    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n        drop y;\n        let z = qcore_acquire(3, true, Failure);\n        drop z;\n    }\n",
        )),
        "Q200"
    );
}

#[test]
fn a_maximum_count_loop_is_not_in_an_entry_or_a_zero_argument_callee() {
    // The entry takes no parameter. The one call that reaches such a loop
    // passes it a count (`source_loop_emission.rs`).
    assert_eq!(
        code(
            "error Failure { Failed; }\n\nfn main(n: u8) -> i32 {\n    [| #summarize |]\n    for i in 0..n { }\n    return 0;\n}\n"
        ),
        "Q020"
    );
    // A helper with a parameter cannot be called without its argument.
    assert_eq!(
        code(
            "error Failure { Failed; }\n\nfn helper(n: u8) -> unit {\n    [| #summarize |]\n    for i in 0..n { }\n    return;\n}\n\nfn main() -> i32 {\n    helper();\n    return 0;\n}\n"
        ),
        "Q020"
    );
}

// --- Shape refusals, and the routes that do not admit the construct. ------

#[test]
fn every_early_exit_and_every_other_statement_is_refused_in_a_body() {
    for statement in [
        "return 0;",
        "break;",
        "continue;",
        "qcore_check(true, Failure);",
        "let y = qcore_acquire(2, false, Failure);",
        "let k = 1;",
        "if (1 < 2) { } else { }",
        "{ }",
    ] {
        assert_eq!(
            code(&entry(&format!(
                "    [| #summarize |]\n    for i in 0..1 {{\n        {statement}\n    }}\n"
            ))),
            "Q097",
            "{statement}"
        );
    }
}

#[test]
fn the_attribute_is_read_exactly_and_licenses_only_the_next_for() {
    assert_eq!(
        code(&entry("    [| #summarize, x |]\n    for i in 0..1 { }\n")),
        "Q097"
    );
    assert_eq!(code(&entry("    [| #summarize |]\n")), "Q097");
    assert_eq!(
        code(&entry("    [| #summarize |]\n    let k = 1;\n")),
        "Q097"
    );
    assert_eq!(
        code(&entry(
            "    if (1 < 2) {\n        [| #summarize |]\n        for i in 0..1 { }\n    } else { }\n"
        )),
        "Q097"
    );
}

#[test]
fn an_unattributed_loop_and_another_clause_keep_their_sequential_refusal() {
    assert_eq!(code(&entry("    for i in 0..2 { }\n")), "Q500");
    assert_eq!(
        code(&entry(
            "    [| #unroll, where #bound < 3 |]\n    for i in 0..2 { }\n"
        )),
        "Q500"
    );
}

#[test]
fn the_buffer_route_still_refuses_the_clause_word() {
    let source = "#import std.buffer;\n\nfn main() -> unit effects { alloc, mut } {\n    let b = bytes(4);\n    [| #summarize |]\n    for i in 0..2 { b[i] = 1; }\n    drop b;\n    return;\n}\n";
    assert_eq!(code(source), "Q097");
}
