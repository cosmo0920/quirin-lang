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

//! Card FQ-14: binds the native allocation-failure witness of the ctraces
//! OTLP encoder's `set_spans` / `set_scope_spans` to the Lean model
//! `QCore.OtelEncodeFailureWitness` through its decision vectors.
//!
//! The witness (`docs/reports/fq-14-otel-proto-phase-b1-caller-prediction/
//! witness.json`) is recorded evidence of native executions of the pinned
//! translation unit; this test does not rerun them. It checks that every
//! injected run agrees with the vector row the Lean model proves, that the
//! leak LeakSanitizer reports is allocated at the line the static rows name,
//! and that the uninjected controls end clean. A record that departs from the
//! model is a failure, never a skip.

use serde_json::Value;

const VECTORS: &str = include_str!("vectors/otel_encode_failure_witness.vectors.json");
const WITNESS: &str =
    include_str!("../../../docs/reports/fq-14-otel-proto-phase-b1-caller-prediction/witness.json");

/// SHA-256 of the pinned `lib/ctraces/src/ctr_encode_opentelemetry.c`
/// (Fluent Bit `66910c10`), whose :876 / :984 the static rows cite.
const ENCODER_SHA256: &str = "dbd81226eafdea85df5a091805cbc43070465be2ea7e8dd5d3b759f27c48d7ee";

/// The call site of each loop's array allocation, as the B1 rows name it.
fn array_site(lp: &str) -> Option<(&'static str, &'static str, u64)> {
    match lp {
        "spans" => Some(("initialize_spans", "set_spans", 876)),
        "scope_spans" => Some(("initialize_scope_spans", "set_scope_spans", 984)),
        _ => None,
    }
}

/// The vector rows: (loop, fail_index) -> (array_leaked, elements_leaked).
fn vector_rows(vectors: &Value) -> Result<Vec<(String, u64, bool, u64)>, String> {
    let tables = vectors["tables"].as_array().ok_or("no tables")?;
    let table = |name: &str| {
        tables
            .iter()
            .find(|t| t["name"] == name)
            .and_then(|t| t["vectors"].as_array())
            .ok_or(format!("no table {name}"))
    };
    let arrays = table("array_leaked")?;
    let elements = table("elements_leaked")?;
    if arrays.len() != elements.len() {
        return Err("tables differ in length".into());
    }
    let mut rows = Vec::new();
    for (a, e) in arrays.iter().zip(elements) {
        if a["input"] != e["input"] {
            return Err(format!("tables disagree on input {}", a["id"]));
        }
        let lp = a["input"]["loop"].as_str().ok_or("loop")?;
        let lp = match lp {
            "spans" => "spans",
            "scopeSpans" => "scope_spans",
            other => return Err(format!("unknown loop {other}")),
        };
        rows.push((
            lp.to_owned(),
            a["input"]["fail_index"].as_u64().ok_or("fail_index")?,
            a["expected"].as_bool().ok_or("array expected")?,
            e["expected"].as_u64().ok_or("elements expected")?,
        ));
    }
    Ok(rows)
}

fn direct_leaks(run: &Value) -> Vec<&Value> {
    run["lsan_leaks"]
        .as_array()
        .map(|leaks| leaks.iter().filter(|l| l["kind"] == "direct").collect())
        .unwrap_or_default()
}

fn frames(leak: &Value) -> Vec<(&str, u64)> {
    leak["encoder_frames"]
        .as_array()
        .map(|fs| {
            fs.iter()
                .map(|f| {
                    (
                        f["function"].as_str().unwrap_or(""),
                        f["line"].as_u64().unwrap_or(0),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Check the witness record against the vector rows. Every vector row must be
/// witnessed by exactly one injected run, and every injected run must match
/// its row; the uninjected controls must return custody and end clean.
fn check_witness(witness: &Value, rows: &[(String, u64, bool, u64)]) -> Result<usize, String> {
    if witness["schema"] != "quirin-fq14-alloc-failure-witness/1" {
        return Err("unknown witness schema".into());
    }
    if witness["encoder_sha256"] != ENCODER_SHA256 {
        return Err("witness was not run on the pinned encoder".into());
    }
    let runs = witness["runs"].as_array().ok_or("no runs")?;
    let mut matched = vec![0usize; rows.len()];
    let mut controls = 0usize;
    for run in runs {
        let scenario = run["scenario"].as_str().unwrap_or("?");
        let lp = run["loop"].as_str().ok_or("loop")?;
        let (array_fn, loop_fn, loop_line) =
            array_site(lp).ok_or(format!("{scenario}: unknown loop {lp}"))?;
        if run["exit"] != 0 || run["array_acquired"] != 1 {
            return Err(format!("{scenario}: run did not reach the leak check"));
        }
        let ordinal = run["fail_ordinal"].as_u64().ok_or("fail_ordinal")?;
        if ordinal == 0 {
            // Control: no injection, custody of the array and every element
            // passes to the caller, and the caller's release ends clean.
            if run["injected"] != false
                || run["result_null"] != false
                || run["array_live_at_return"] != 1
                || run["elements_live_at_return"] != run["elements"]
                || run["lsan_leaks_reported"] != false
            {
                return Err(format!("{scenario}: control is not clean"));
            }
            controls += 1;
            continue;
        }
        if run["injected"] != true || run["injected_caller"] != run["element_caller"] {
            return Err(format!(
                "{scenario}: injection did not land in the element allocator"
            ));
        }
        if run["result_null"] != true {
            return Err(format!("{scenario}: the failure exit did not return NULL"));
        }
        let index = ordinal - 1;
        let row = rows
            .iter()
            .position(|(l, k, _, _)| l == lp && *k == index)
            .ok_or(format!("{scenario}: no vector row for ({lp}, {index})"))?;
        let (_, _, array_leaked, elements_leaked) = &rows[row];
        let array_live = run["array_live_at_return"].as_u64().ok_or("array live")?;
        let elements_live = run["elements_live_at_return"]
            .as_u64()
            .ok_or("elements live")?;
        if (array_live == 1) != *array_leaked || elements_live != *elements_leaked {
            return Err(format!(
                "{scenario}: ledger (array {array_live}, elements {elements_live}) departs from the model"
            ));
        }
        // LeakSanitizer, independently of the ledger: a direct leak of the
        // array exactly when the model says it leaks, allocated at the line
        // the static row names.
        let direct = direct_leaks(run);
        let array_leak = direct.iter().any(|l| {
            let fs = frames(l);
            fs.len() == 2 && fs[0].0 == array_fn && fs[1] == (loop_fn, loop_line)
        });
        if array_leak != *array_leaked {
            return Err(format!(
                "{scenario}: LSan array leak {array_leak}, model {array_leaked}"
            ));
        }
        let element_fn = run["element_caller"].as_str().ok_or("element caller")?;
        let element_leaks = direct
            .iter()
            .filter(|l| frames(l).first().map(|f| f.0) == Some(element_fn))
            .count() as u64;
        if element_leaks != *elements_leaked {
            return Err(format!(
                "{scenario}: LSan element leaks {element_leaks}, model {elements_leaked}"
            ));
        }
        if direct.len() as u64 != u64::from(array_leak) + element_leaks {
            return Err(format!("{scenario}: a direct leak the model does not name"));
        }
        matched[row] += 1;
    }
    if matched.iter().any(|&n| n != 1) {
        return Err(format!("vector rows not each witnessed once: {matched:?}"));
    }
    if controls != 2 {
        return Err(format!("expected 2 controls, found {controls}"));
    }
    Ok(runs.len())
}

fn load() -> (Value, Vec<(String, u64, bool, u64)>) {
    let vectors: Value = serde_json::from_str(VECTORS).expect("vectors parse");
    let witness: Value = serde_json::from_str(WITNESS).expect("witness parses");
    let rows = vector_rows(&vectors).expect("vector rows");
    (witness, rows)
}

/// Mirror of `QCore.OtelEncodeFailureWitness.arrayLeaked` / `elementsLeaked`.
fn model(lp: &str, k: u64) -> (bool, u64) {
    let released = match lp {
        "spans" => k,
        _ => k.saturating_sub(1),
    };
    (k == 0, k - released)
}

#[test]
fn vectors_match_model_mirror() {
    let (_, rows) = load();
    assert_eq!(rows.len(), 4);
    for (lp, k, array, elements) in &rows {
        assert_eq!(model(lp, *k), (*array, *elements), "({lp}, {k})");
    }
}

#[test]
fn native_witness_matches_lean_vectors() {
    let (witness, rows) = load();
    assert_eq!(check_witness(&witness, &rows), Ok(6));
}

#[test]
fn first_failure_rows_are_the_b1_rows() {
    // The two provisional Unsafe custody rows of OTEL-PROTO-PHASE-B1: a
    // first-element failure leaves the array acquired at :876 / :984 held.
    let (witness, _) = load();
    for (scenario, line) in [("spans_fail_first", 876), ("scope_fail_first", 984)] {
        let run = witness["runs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["scenario"] == scenario)
            .unwrap();
        let direct = direct_leaks(run);
        assert_eq!(direct.len(), 1, "{scenario}");
        assert_eq!(
            frames(direct[0]).last().map(|f| f.1),
            Some(line),
            "{scenario}"
        );
    }
}

#[test]
fn departing_records_are_refused() {
    let (witness, rows) = load();
    let mutate = |scenario: &str, field: &str, value: Value| {
        let mut w = witness.clone();
        for run in w["runs"].as_array_mut().unwrap() {
            if run["scenario"] == scenario {
                run[field] = value.clone();
            }
        }
        w
    };
    // A ledger claiming the guarded exit released the array.
    assert!(
        check_witness(
            &mutate("spans_fail_first", "array_live_at_return", 0.into()),
            &rows
        )
        .is_err()
    );
    // A ledger hiding the off-by-one element leak.
    assert!(
        check_witness(
            &mutate("scope_fail_second", "elements_live_at_return", 0.into()),
            &rows
        )
        .is_err()
    );
    // LeakSanitizer reporting nothing for a leaking run.
    assert!(
        check_witness(
            &mutate("scope_fail_first", "lsan_leaks", Value::Array(vec![])),
            &rows
        )
        .is_err()
    );
    // An injection that landed elsewhere.
    assert!(
        check_witness(
            &mutate("spans_fail_second", "injected_caller", "set_span".into()),
            &rows
        )
        .is_err()
    );
    // A control that leaked.
    assert!(
        check_witness(
            &mutate("spans_no_failure", "lsan_leaks_reported", true.into()),
            &rows
        )
        .is_err()
    );
    // A run on another encoder.
    let mut other = witness.clone();
    other["encoder_sha256"] = "0".repeat(64).into();
    assert!(check_witness(&other, &rows).is_err());
    // A vector row nothing witnesses.
    let mut extra = rows.clone();
    extra.push(("spans".into(), 2, false, 0));
    assert!(check_witness(&witness, &extra).is_err());
}
