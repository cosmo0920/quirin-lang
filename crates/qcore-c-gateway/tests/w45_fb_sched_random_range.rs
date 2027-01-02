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

//! Card **W45-FB-SCHED-RANDOM-RANGE** (census `EP-L096`, `src/flb_scheduler.c:106-108`)
//! — LLP64-safe conformance suite verifying fail-closed enforcement for
//! `random_uniform`'s rejection loop and its `1 <= range <= RAND_MAX` precondition:
//!
//! 1. **Unbounded rejection `while (r >= limit)` loop refused (`no-counter`)**:
//!    `random_uniform`'s rejection loop carries no deterministic decreasing
//!    measure and is refused fail-closed by `analyze_loop_measures_c11`.
//! 2. **Other rejection-loop spellings fail closed**: `do ... while (r >= limit)`
//!    (`no-counter`), `for (; r >= limit; r = q_rand())` (`step-not-increment`),
//!    and `for (int i = 0; r >= limit; i++)` (`test-not-less-than`) all refuse
//!    a measure.
//! 3. **Bounded counted-loop positive control admits a measure**: adding a
//!    constant upper bound (`i < Q_MAX_TRIES && r >= limit`) or stable formal
//!    bound (`i < max_tries && r >= limit`) admits a checked `Measure`.
//! 4. **C integer arithmetic obligations (`11q`) fail closed**: without a
//!    `1 <= range <= RAND_MAX` precondition, `random_uniform` yields
//!    `NumericVerdict::Unknown` with open `DivisionByZero` and `SignedOverflow`.
//! 5. **Custody analysis fails closed on the rejection loop vs `Safe` control**:
//!    a scheduler helper holding an owned buffer across `random_uniform`'s
//!    uncontracted rejection loop yields `AnalysisStatus::Unknown` (never
//!    `Safe`), while a bounded custody control certifies `AnalysisStatus::Safe`.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`,
//! `ptr<mut, u8>`, `-> unit`, no plain `long`/`unsigned long` at contract
//! positions, no `typedef enum`, no hosted headers).

use std::collections::BTreeMap;

use qcore_c_gateway::c_numeric::{Fault, Status};
use qcore_c_gateway::c_numeric_obligations::{
    NumericTarget, NumericVerdict, analyze_numeric_obligations,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_c_gateway::loop_measure::{
    BoundKind, Conjunct, FunctionMeasures, LoopFact, Refusal, Shape, analyze_loop_measures_c11,
    decide,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn q_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_record_delay(p: ptr<mut, u8>, delay: i32) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_borrowed(delay);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` and `int` match Clang's target
// model on both LP64 Linux and LLP64 Windows MSVC without hosted headers;
// no plain `long` at contract positions and no `typedef enum`.
const CUSTODY_PRELUDE: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
void *q_alloc(my_size_t n);\n\
void q_free(void *p);\n\
void q_record_delay(void *p, int delay);\n\
int q_rand(void);\n";

const RANDOM_UNIFORM_SOURCE: &str = "\
#define Q_RAND_MAX 2147483647\n\
int q_rand(void);\n\
int random_uniform(int min, int max) {\n\
    int range = max - min + 1;\n\
    int copies = Q_RAND_MAX / range;\n\
    int limit = copies * range;\n\
    int r = q_rand();\n\
    while (r >= limit) {\n\
        r = q_rand();\n\
    }\n\
    return (r % range) + min;\n\
}\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w45_fb_sched_random_range.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic scheduler contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent w45_fb_sched_random_range test: {reason}");
            false
        }
    }
}

fn measure_function(source: &str, name: &str) -> FunctionMeasures {
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let report = analyze_loop_measures_c11(&unit, &[name.to_owned()])
        .unwrap_or_else(|error| panic!("loop_measure rejected fixture `{name}`: {error}\n{source}"));
    assert_eq!(report.functions.len(), 1, "only the selected function");
    report
        .function(name)
        .unwrap_or_else(|| panic!("no `{name}` in fixture"))
        .clone()
}

fn only_loop(source: &str, name: &str) -> LoopFact {
    let func = measure_function(source, name);
    assert_eq!(func.loops.len(), 1, "expected 1 loop in `{name}`: {func:?}");
    func.loops[0].clone()
}

fn analyze_custody(body: &str, entry: &str) -> AnalysisStatus {
    let source = format!("{CUSTODY_PRELUDE}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            &certificate.summary
        }
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("Unknown carries partial summary")
        }
    };
    summary.functions[entry].status
}

#[test]
fn random_uniform_rejection_while_loop_refused_by_loop_measure() {
    if !clang_available() {
        return;
    }
    let fact = only_loop(RANDOM_UNIFORM_SOURCE, "random_uniform");
    assert_eq!(fact.kind, "while");
    assert!(
        fact.measure.is_none(),
        "unbounded rejection loop must not admit a deterministic measure: {fact:?}"
    );
    assert_eq!(fact.refusal, Some("no-counter"));
}

#[test]
fn rejection_loop_variants_fail_closed_without_measure() {
    // Pure decision-table parity with QCore.W45FbSchedRandomRange / CountedLoopMeasure.
    let while_shape = Shape {
        is_for: false,
        ..Default::default()
    };
    assert_eq!(decide(&while_shape), Some(Refusal::NoCounter));

    let for_no_inc_shape = Shape {
        is_for: true,
        step_increment: false,
        ..Default::default()
    };
    assert_eq!(decide(&for_no_inc_shape), Some(Refusal::StepNotIncrement));

    let for_no_bound_shape = Shape {
        is_for: true,
        step_increment: true,
        counter_local_integer: true,
        init_constant: true,
        conjuncts: Vec::new(),
        ..Default::default()
    };
    assert_eq!(decide(&for_no_bound_shape), Some(Refusal::TestNotLessThan));

    let bounded_shape = Shape {
        is_for: true,
        step_increment: true,
        counter_local_integer: true,
        init_constant: true,
        conjuncts: vec![Conjunct {
            preserving: true,
            constant: true,
            local: false,
            written: false,
            address_taken: false,
            narrow: false,
            fits_counter: true,
        }],
        ..Default::default()
    };
    assert_eq!(decide(&bounded_shape), None);

    if !clang_available() {
        return;
    }

    // `do { r = q_rand(); } while (r >= limit);` -> refused (`no-counter`).
    let do_fact = only_loop(
        "int q_rand(void);\n\
         int subject(int limit) {\n\
             int r;\n\
             do {\n\
                 r = q_rand();\n\
             } while (r >= limit);\n\
             return r;\n\
         }\n",
        "subject",
    );
    assert_eq!(do_fact.kind, "do");
    assert!(do_fact.measure.is_none());
    assert_eq!(do_fact.refusal, Some("no-counter"));

    // `for (; r >= limit; r = q_rand()) {}` -> refused (`step-not-increment`).
    let for_no_inc = only_loop(
        "int q_rand(void);\n\
         int subject(int limit) {\n\
             int r = q_rand();\n\
             for (; r >= limit; r = q_rand()) {}\n\
             return r;\n\
         }\n",
        "subject",
    );
    assert_eq!(for_no_inc.kind, "for");
    assert!(for_no_inc.measure.is_none());
    assert_eq!(for_no_inc.refusal, Some("step-not-increment"));

    // `for (int i = 0; r >= limit; i++)` -> refused (`test-not-less-than`).
    let for_no_bound = only_loop(
        "int q_rand(void);\n\
         int subject(int limit) {\n\
             int r = q_rand();\n\
             for (int i = 0; r >= limit; i++) {\n\
                 r = q_rand();\n\
             }\n\
             return r;\n\
         }\n",
        "subject",
    );
    assert_eq!(for_no_bound.kind, "for");
    assert!(for_no_bound.measure.is_none());
    assert_eq!(for_no_bound.refusal, Some("test-not-less-than"));
}

#[test]
fn bounded_counted_loop_positive_control_admits_measure() {
    if !clang_available() {
        return;
    }

    // Positive control 1: constant attempt cap alongside the rejection test.
    let const_fact = only_loop(
        "#define Q_RAND_MAX 2147483647\n\
         #define Q_MAX_TRIES 64\n\
         int q_rand(void);\n\
         int random_uniform_bounded(int min, int max) {\n\
             int range = max - min + 1;\n\
             int copies = Q_RAND_MAX / range;\n\
             int limit = copies * range;\n\
             int r = q_rand();\n\
             for (int i = 0; i < Q_MAX_TRIES && r >= limit; i++) {\n\
                 r = q_rand();\n\
             }\n\
             return (r % range) + min;\n\
         }\n",
        "random_uniform_bounded",
    );
    assert_eq!(const_fact.kind, "for");
    assert!(const_fact.refusal.is_none(), "{const_fact:?}");
    let const_measure = const_fact
        .measure
        .expect("bounded counted loop must admit a measure");
    assert_eq!(const_measure.bound_kind, BoundKind::Constant);
    assert_eq!(const_measure.bound, "64");
    assert_eq!(const_measure.init, 0);
    assert_eq!(const_measure.max_iterations, 64);
    assert_eq!(const_measure.counter, "i");
    assert_eq!(const_measure.measure, "64 - i");

    // Positive control 2: stable formal upper bound alongside the rejection test.
    let stable_fact = only_loop(
        "int q_rand(void);\n\
         int random_uniform_stable_bound(int limit, int max_tries) {\n\
             int r = q_rand();\n\
             for (int i = 0; i < max_tries && r >= limit; i++) {\n\
                 r = q_rand();\n\
             }\n\
             return r;\n\
         }\n",
        "random_uniform_stable_bound",
    );
    assert_eq!(stable_fact.kind, "for");
    assert!(stable_fact.refusal.is_none(), "{stable_fact:?}");
    let stable_measure = stable_fact
        .measure
        .expect("stable-formal counted loop must admit a measure");
    assert_eq!(stable_measure.bound_kind, BoundKind::StableLocal);
    assert_eq!(stable_measure.bound, "max_tries");
    assert_eq!(stable_measure.init, 0);
    assert_eq!(stable_measure.counter, "i");
    assert_eq!(stable_measure.measure, "max_tries - i");
}

#[test]
fn random_uniform_numeric_obligations_fail_closed_without_range_precondition() {
    if !clang_available() {
        return;
    }
    let unit = C11TranslationUnit {
        source: RANDOM_UNIFORM_SOURCE,
        ..Default::default()
    };
    let report = analyze_numeric_obligations(&unit, NumericTarget::Default)
        .unwrap_or_else(|error| panic!("numeric obligation analysis failed: {error}"));
    let func = report
        .function("random_uniform")
        .expect("random_uniform must appear in numeric report");
    assert_eq!(
        func.verdict,
        NumericVerdict::Unknown,
        "random_uniform without 1 <= range <= RAND_MAX must fail closed as Unknown"
    );
    let open_faults: Vec<Fault> = func
        .with_status(Status::Open)
        .into_iter()
        .map(|(_, fault)| fault)
        .collect();
    assert!(
        open_faults.contains(&Fault::DivisionByZero),
        "expected open DivisionByZero when range may be 0, got {open_faults:?}"
    );
    assert!(
        open_faults.contains(&Fault::SignedOverflow),
        "expected open SignedOverflow on max - min + 1 / copies * range, got {open_faults:?}"
    );
}

#[test]
fn random_uniform_custody_fails_closed_vs_bounded_safe_control() {
    if !clang_available() {
        return;
    }

    // Negative control: owned buffer held across an unbounded rejection loop
    // calling uncontracted `q_rand()` must fail closed (Unknown, never Safe).
    let status = analyze_custody(
        "#define Q_RAND_MAX 2147483647\n\
         int subject(int min, int max) {\n\
             void *p = q_alloc(16);\n\
             if (p == (void *)0) {\n\
                 return -1;\n\
             }\n\
             int range = max - min + 1;\n\
             int copies = Q_RAND_MAX / range;\n\
             int limit = copies * range;\n\
             int r = q_rand();\n\
             while (r >= limit) {\n\
                 r = q_rand();\n\
             }\n\
             q_record_delay(p, (r % range) + min);\n\
             q_free(p);\n\
             return 0;\n\
         }",
        "subject",
    );
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "unbounded rejection loop with uncontracted rand must never certify Safe"
    );
    assert_eq!(status, AnalysisStatus::Unknown);

    // Positive control: bounded custody path with contracted callees certifies Safe.
    let safe_status = analyze_custody(
        "int subject(int delay) {\n\
             void *p = q_alloc(16);\n\
             if (p == (void *)0) {\n\
                 return -1;\n\
             }\n\
             q_record_delay(p, delay);\n\
             q_free(p);\n\
             return 0;\n\
         }",
        "subject",
    );
    assert_eq!(
        safe_status,
        AnalysisStatus::Safe,
        "bounded custody control with contracted callees must certify Safe"
    );
}
