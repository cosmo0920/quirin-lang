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

//! Card **QUIRIN-AUDIT-CONNECT** Part A: `measure chain` over small
//! synthetic native-comparison records and measured side directories — a
//! clean three-step chain, links broken by a commit, an inputs digest and a
//! contract bundle, an incomplete route, a cancelling move, a cascade, an
//! evidence change with no verdict move, a rekeyed row and an unattributed
//! new `Safe`.

mod support;

use std::path::{Path, PathBuf};

use quirin_audit_plugin::Request;
use quirin_audit_plugin::testing::invoke;
use serde_json::{Value, json};
use support::{PLUGIN, after_units, before_units, scratch, write_route};

const KEY: &str = "lib::a.c::unit#0::resource-custody.v1::lib";

fn row(function: &str) -> String {
    format!("{KEY}::{function}#0")
}

fn side(revision: &str, bundles: &str, database: &str) -> Value {
    json!({
        "spec": format!("rev:{revision}"), "kind": "rev", "revision": revision,
        "build_commit": revision, "link_resolution": false,
        "binary": {"sha256": format!("bin-{revision}")},
        "bundles": {"contract": bundles},
        "inputs": {"corpus": {"route_digest": "r1", "databases_as_spelled": {"db": database},
                              "source_date_epoch": 1, "spelling": "mirror"}},
    })
}

fn entry(moves: &[(&str, &str, &str)], content: &[(&str, &str)]) -> Value {
    json!({
        "status": "complete", "incomplete_because": [],
        "totals": {"before": {"function_status": {"Safe": 1, "Unknown": 2}},
                   "after": {"function_status": {"Safe": 2, "Unknown": 1}}},
        "function_rows": {"moved": moves.len(), "content_changed": content.len()},
        "moves": moves.iter().map(|(f, b, a)| json!({"row": row(f), "status": [b, a],
            "leaves_added": [], "leaves_removed": [], "other_fields_changed": []}))
            .collect::<Vec<_>>(),
        "content_changes": content.iter().map(|(f, s)| json!({"row": row(f), "status": [s, s],
            "leaves_added": [{"category": "unsupported", "description": "x"}],
            "leaves_removed": [], "other_fields_changed": ["contract_dependencies"],
            "contract_dependencies": {"before": {"declarations": ["malloc"]},
                                      "after": {"declarations": ["calloc", "malloc"]}}}))
            .collect::<Vec<_>>(),
        "unmatched": [], "unit_moves": [], "unit_field_differences": {},
        "unmatched_units": [], "conflicts": {"before": [], "after": []},
        "status_deltas": {}, "composition": {"conflicts": []},
    })
}

struct Step<'a> {
    before: (&'a str, &'a str, &'a str),
    after: (&'a str, &'a str, &'a str),
    entry: Value,
    declared: Option<Value>,
}

fn record(step: &Step<'_>) -> Value {
    let (b, a) = (step.before, step.after);
    json!({
        "schema": "quirin-native-comparison/1",
        "tool": {"name": "quirin-audit-measure", "version": "0.1.0", "sha256": "tool"},
        "status": "complete",
        "sides": {"base": side(b.0, b.1, b.2), "tip": side(a.0, a.1, a.2)},
        "comparisons": [{"comparison": "base->tip", "before": "base", "after": "tip",
                         "routes": {"corpus": step.entry}}],
        "declared": step.declared.clone().unwrap_or(Value::Null),
    })
}

fn write(directory: &Path, name: &str, value: &Value) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, serde_json::to_string_pretty(value).unwrap()).unwrap();
    path
}

fn run(directory: &Path, arguments: Vec<String>) -> (bool, Value) {
    let output = directory.join("out");
    std::fs::create_dir_all(&output).unwrap();
    let mut all = vec!["chain".to_owned()];
    all.extend(arguments);
    let request = Request::new("measure", all, directory, &output.canonicalize().unwrap());
    let invocation = invoke(Path::new(PLUGIN), &request).unwrap();
    let response = invocation.response.expect("a response");
    let completed = response.outcome == quirin_audit_plugin::Outcome::Completed;
    let chain: Value =
        serde_json::from_str(&std::fs::read_to_string(output.join("chain.json")).unwrap()).unwrap();
    (completed, chain)
}

fn steps(directory: &Path, steps: &[Step<'_>]) -> Vec<String> {
    steps
        .iter()
        .enumerate()
        .flat_map(|(index, step)| {
            let path = write(directory, &format!("step{index}.json"), &record(step));
            ["--step".to_owned(), path.display().to_string()]
        })
        .collect()
}

fn rows(chain: &Value) -> &Vec<Value> {
    chain["segments"][0]["routes"]["corpus"]["rows"]
        .as_array()
        .unwrap()
}

fn find<'a>(chain: &'a Value, function: &str) -> &'a Value {
    rows(chain)
        .iter()
        .find(|entry| entry["row"] == json!(row(function)))
        .unwrap_or_else(|| panic!("no row {function}"))
}

const R1: (&str, &str, &str) = ("r1", "c1", "d1");
const R2: (&str, &str, &str) = ("r2", "c2", "d1");
const R3: (&str, &str, &str) = ("r3", "c3", "d1");
const R4: (&str, &str, &str) = ("r4", "c3", "d1");

fn declared(path: &str, unpredicted: &[&str]) -> Value {
    json!({"comparison": "base->tip", "path": path, "sha256": "p", "result": "match",
           "routes": {"corpus": {"declared": true, "result": "match", "missing": [],
               "delta_mismatches": [],
               "unpredicted": unpredicted.iter().map(|f| json!({"row": row(f)}))
                   .collect::<Vec<_>>()}}})
}

#[test]
fn a_clean_three_step_chain_reconciles_cancels_and_cascades() {
    let directory = scratch("chain-clean");
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: entry(
                &[("f", "Unknown", "Safe"), ("g", "Unknown", "Pending")],
                &[("e", "Unknown")],
            ),
            declared: Some(declared("card-1/PREDICTION.md", &[])),
        },
        Step {
            before: R2,
            after: R3,
            entry: entry(&[("f", "Safe", "Unknown"), ("g", "Pending", "Safe")], &[]),
            declared: Some(declared("card-2/PREDICTION.md", &[])),
        },
        Step {
            before: R3,
            after: R4,
            entry: entry(&[], &[]),
            declared: None,
        },
    ];
    let (completed, record) = run(&directory, steps(&directory, &chain));
    assert_eq!(record["schema"], "quirin-measure-chain/2");
    assert_eq!(record["status"], "complete", "{record:#}");
    assert!(completed);
    assert!(
        record["links"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["joined"] == true)
    );
    // A cancelled move stays reported with its verdict at every side.
    let f = find(&record, "f");
    assert_eq!(
        f["verdicts"],
        json!(["Unknown", "Safe", "Unknown", "Unknown"])
    );
    assert_eq!(f["pattern"], "cancelled");
    assert_eq!(f["moved_in"], json!([1, 2]));
    assert_eq!(f["net"], json!(["Unknown", "Unknown"]));
    // A cascade: Unknown -> Pending -> Safe.
    let g = find(&record, "g");
    assert_eq!(g["pattern"], "cascade");
    assert_eq!(g["net"], json!(["Unknown", "Safe"]));
    assert_eq!(g["new_safe_in"], json!([2]));
    assert_eq!(g["review"], false, "attributed to card-2");
    assert_eq!(g["attributed"][1]["declared"], "card-2/PREDICTION.md");
    // An evidence change with no verdict move is listed with its dependency
    // change.
    let e = find(&record, "e");
    assert_eq!(e["pattern"], "evidence-only");
    assert_eq!(
        e["verdicts"],
        json!(["Unknown", "Unknown", "Unknown", "Unknown"])
    );
    assert_eq!(
        e["evidence"][0]["evidence"]["contract_dependencies"]["declarations"]["added"],
        json!(["\"calloc\""])
    );
    assert_eq!(
        record["segments"][0]["contract_changes"][0]["bundles"]["contract"]["before"],
        "c1"
    );
    assert_eq!(record["unattributed_new_safe"], json!([]));
}

fn refused_formulas(record: &Value, link: usize) -> Vec<String> {
    record["links"][link]["refused_because"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["formula"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_broken_link_is_refused_by_name_and_never_bridged() {
    for (later_before, expected) in [
        (("rX", "c2", "d1"), "cx_refuse_revision"),
        (("r2", "c2", "d9"), "cx_refuse_inputs"),
        (("r2", "cX", "d1"), "cx_refuse_bundles"),
    ] {
        let directory = scratch(&format!("chain-broken-{expected}"));
        let chain = [
            Step {
                before: R1,
                after: R2,
                entry: entry(&[("f", "Unknown", "Safe")], &[]),
                declared: Some(declared("c/PREDICTION.md", &[])),
            },
            Step {
                before: later_before,
                after: R3,
                entry: entry(&[("f", "Safe", "Unknown")], &[]),
                declared: Some(declared("c/PREDICTION.md", &[])),
            },
        ];
        let (completed, record) = run(&directory, steps(&directory, &chain));
        assert!(!completed);
        assert_eq!(record["status"], "refused");
        // (A fixture side's analyzer and build commit follow its revision, so
        // a revision break names those too.)
        assert!(
            refused_formulas(&record, 0).contains(&expected.to_owned()),
            "{expected}: {:?}",
            refused_formulas(&record, 0)
        );
        if expected != "cx_refuse_revision" {
            assert_eq!(refused_formulas(&record, 0), vec![expected.to_owned()]);
        }
        // Two segments, each reconciled alone: no row crosses the break.
        assert_eq!(record["segments"].as_array().unwrap().len(), 2);
        let first = &record["segments"][0]["routes"]["corpus"]["rows"][0];
        assert_eq!(first["verdicts"], json!(["Unknown", "Safe"]));
    }
    // An unrecorded analyzer (a baseline side) refuses the link too.
    let directory = scratch("chain-unrecorded");
    let mut second = record(&Step {
        before: R2,
        after: R3,
        entry: entry(&[], &[]),
        declared: None,
    });
    second["sides"]["base"]["binary"] = Value::Null;
    let first = write(
        &directory,
        "a.json",
        &record(&Step {
            before: R1,
            after: R2,
            entry: entry(&[], &[]),
            declared: None,
        }),
    );
    let second = write(&directory, "b.json", &second);
    let (_, chain) = run(
        &directory,
        vec![
            "--step".into(),
            first.display().to_string(),
            "--step".into(),
            second.display().to_string(),
        ],
    );
    assert_eq!(refused_formulas(&chain, 0), vec!["cx_refuse_unrecorded"]);
}

#[test]
fn an_incomplete_route_and_a_rekeyed_row_are_named() {
    let directory = scratch("chain-incomplete");
    let mut second = entry(&[], &[]);
    second["status"] = json!("incomplete");
    second["unmatched"] = json!([
        {"row": format!("{KEY}::f#0"), "only": "before", "status": "Unknown"},
        {"row": "lib::a.c::unit#1::resource-custody.v1::lib::f#0", "only": "after",
         "status": "Unknown"},
    ]);
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: entry(&[], &[]),
            declared: None,
        },
        Step {
            before: R2,
            after: R3,
            entry: second,
            declared: None,
        },
    ];
    let (completed, record) = run(&directory, steps(&directory, &chain));
    assert!(!completed);
    assert_eq!(record["status"], "incomplete");
    let route = &record["segments"][0]["routes"]["corpus"];
    assert_eq!(route["status"], "incomplete");
    let causes: Vec<&str> = route["incomplete_because"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["cause"]["formula"].as_str().unwrap())
        .collect();
    assert!(causes.contains(&"cx_incomplete_status"));
    assert!(causes.contains(&"cx_incomplete_unmatched"));
    assert_eq!(route["rekeyed"][0]["kind"], "function");
    assert_eq!(
        route["net_status_delta"],
        "not derived: the route's chain is incomplete"
    );
}

#[test]
fn an_unattributed_new_safe_is_flagged_and_fails_the_run() {
    let directory = scratch("chain-unattributed");
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: entry(&[("f", "Unknown", "Safe")], &[]),
            declared: Some(declared("c/PREDICTION.md", &["f"])),
        },
        Step {
            before: R2,
            after: R3,
            entry: entry(&[("g", "Safe", "Unknown")], &[]),
            declared: None,
        },
    ];
    let (completed, record) = run(&directory, steps(&directory, &chain));
    assert!(!completed, "an unattributed new Safe fails the run");
    assert_eq!(record["status"], "complete");
    assert_eq!(
        record["unattributed_new_safe"][0]["formula"],
        "cx_unattributed_new_safe_is_reviewed"
    );
    assert_eq!(record["unattributed_new_safe"][0]["row"], row("f"));
    // The move to Unknown is unattributed but needs no review.
    assert!(
        record["unattributed_moves"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["row"] == json!(row("g")))
    );
    // A `--declared` block for step 1 attributes the move.
    let prediction = directory.join("PREDICTION.md");
    std::fs::write(
        &prediction,
        "```measure-prediction\nroute corpus\nmove f Unknown -> Safe\n```\n",
    )
    .unwrap();
    let mut arguments = steps(&directory, &chain);
    arguments.extend(["--declared".into(), format!("1={}", prediction.display())]);
    let (completed, record) = run(&directory, arguments);
    assert!(completed, "{record:#}");
    assert_eq!(record["unattributed_new_safe"], json!([]));
    // A landing's card measured and predicted the same move: its own record
    // attributes it (`--attribute`); a card that measured it unpredicted
    // does not.
    for (unpredicted, attributed) in [(&[][..], true), (&["f"][..], false)] {
        let card = write(
            &directory,
            "card.json",
            &crate::record(&Step {
                before: R1,
                after: ("rc", "cc", "d1"),
                entry: entry(&[("f", "Unknown", "Safe")], &[]),
                declared: Some(declared("card/PREDICTION.md", unpredicted)),
            }),
        );
        let mut arguments = steps(&directory, &chain);
        arguments.extend(["--attribute".into(), format!("1={}", card.display())]);
        let (completed, attributed_record) = run(&directory, arguments);
        assert_eq!(completed, attributed, "{attributed_record:#}");
        assert_eq!(
            attributed_record["unattributed_new_safe"]
                .as_array()
                .unwrap()
                .is_empty(),
            attributed
        );
    }
}

fn run_json(directory: &Path, revision: &str) -> Value {
    json!({
        "schema": "quirin-measure-run/1", "side": directory.file_name().unwrap().to_str(),
        "revision": revision, "build_commit": revision,
        "binary": {"sha256": format!("bin-{revision}")},
        "bundles": {"contract": "c"},
        "routes": {"slice": {"exit": 0, "inputs": {"route_digest": "r"},
            "route_definition": {"name": "slice", "profile": "fixture-profile",
                "kind": "configured-selection", "checkout": "inputs/checkout",
                "compile_database": {"path": "inputs/compile_commands.json"},
                "selection": "s.json", "profile_directory": "p", "link_map": {"path": "l.json"},
                "clang": "clang", "tracked": []}}},
    })
}

#[test]
fn a_move_beside_a_dependency_change_lists_it_and_still_needs_a_prediction() {
    let directory = scratch("chain-dependency");
    let graph = |sha: &str| {
        json!({"graph_sha256": sha, "dependencies": [{
            "id": "quirin-provider-acme:acme_open->quirin-provider-libc:malloc",
            "dependent": "acme_open", "target_function": "malloc",
            "target_identity": {"sha256": sha}}]})
    };
    let mut moved = entry(&[("f", "Unknown", "Safe")], &[]);
    moved["moves"][0]["contract_dependencies"] = json!({
        "before": {"declarations": ["acme_open"]}, "after": {"declarations": ["acme_open"]}});
    moved["dependency_graph"] = json!({"before": graph("old"), "after": graph("new")});
    let mut first = entry(&[], &[]);
    first["dependency_graph"] = json!({"before": graph("old"), "after": graph("old")});
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: first,
            declared: None,
        },
        Step {
            before: R2,
            after: R3,
            entry: moved,
            declared: None,
        },
    ];
    let (completed, chained) = run(&directory, steps(&directory, &chain));
    assert_eq!(chained["links"][0]["joined"], true, "{chained:#}");
    let f = find(&chained, "f");
    assert_eq!(
        f["dependency_changes"]["formula"],
        "cx_dependency_change_listed"
    );
    assert_eq!(
        f["dependency_changes"]["declarations"],
        json!(["acme_open"])
    );
    // A dependency change is listed, never an attribution: the new Safe is
    // still flagged.
    assert_eq!(f["review"], true);
    assert!(!completed);
    // A side whose graph differs across a link refuses the link.
    let mut broken = record(&Step {
        before: R2,
        after: R3,
        entry: entry(&[], &[]),
        declared: None,
    });
    broken["comparisons"][0]["routes"]["corpus"]["dependency_graph"] =
        json!({"before": graph("other"), "after": graph("other")});
    let path = write(&directory, "broken.json", &broken);
    let mut arguments = steps(&directory, &chain[..1]);
    arguments.extend(["--step".into(), path.display().to_string()]);
    let (_, refused) = run(&directory, arguments);
    assert_eq!(
        refused_formulas(&refused, 0),
        vec!["cx_refuse_dependency_graph".to_owned()]
    );
}

#[test]
fn measured_side_directories_chain_without_remeasurement() {
    let directory = scratch("chain-runs");
    let sides: Vec<PathBuf> = ["a", "b", "c"]
        .iter()
        .map(|name| directory.join("sides").join(name))
        .collect();
    let units = [before_units(), after_units(), after_units()];
    for ((side, units), revision) in sides.iter().zip(&units).zip(["r1", "r2", "r3"]) {
        std::fs::create_dir_all(side).unwrap();
        write_route(side, "slice", units, Some(revision));
        write(side, "run.json", &run_json(side, revision));
    }
    let arguments = vec![
        "--runs".into(),
        sides[0].display().to_string(),
        sides[1].display().to_string(),
        "--runs".into(),
        sides[1].display().to_string(),
        sides[2].display().to_string(),
    ];
    let (_, record) = run(&directory, arguments);
    assert_eq!(record["links"][0]["joined"], true, "{record:#}");
    // `h` appears in step 1 only: unmatched, so the route is incomplete and
    // named; `f` moves Unknown -> Safe and stays.
    let route = &record["segments"][0]["routes"]["slice"];
    let f = route["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["row"].as_str().unwrap().ends_with("::f#0"))
        .unwrap();
    assert_eq!(f["verdicts"], json!(["Unknown", "Safe", "Safe"]));
    assert_eq!(f["review"], true, "no prediction attributes it");
    assert_eq!(route["status"], "incomplete");
}

#[test]
fn malformed_invocations_refuse() {
    for arguments in [
        vec!["--step".to_owned(), "a.json".to_owned()],
        vec!["--declared".to_owned(), "1=x".to_owned()],
        vec!["--frobnicate".to_owned()],
    ] {
        assert!(quirin_audit_plugin_measure::chain::parse(&arguments).is_err());
    }
    assert!(
        quirin_audit_plugin_measure::chain::parse(&[
            "--step".into(),
            "a".into(),
            "--step".into(),
            "b".into(),
            "--declared".into(),
            "3=p".into()
        ])
        .unwrap_err()
        .contains("step 3")
    );
}

#[test]
fn declared_revision_blocks_select_active_and_refuse_unmarked_duplicates() {
    let directory = scratch("chain-declared-revisions");
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: entry(&[("f", "Unknown", "Safe")], &[]),
            declared: None,
        },
        Step {
            before: R2,
            after: R3,
            entry: entry(&[], &[]),
            declared: None,
        },
    ];

    // Multi-block PREDICTION.md with explicit revision + for-the-record block:
    // selects the active revision (`f`), not the initial block or record block.
    let revised = directory.join("PREDICTION-revised.md");
    std::fs::write(
        &revised,
        "\
# Prediction

```measure-prediction
route corpus
move superseded_fn Unknown -> Safe
```

## Revision

```measure-prediction revision=2
route corpus
move f Unknown -> Safe
```

## Post-landing record

```measure-prediction for-the-record
route corpus
move post_landing_fn Unknown -> Safe
```
",
    )
    .unwrap();
    let mut arguments = steps(&directory, &chain);
    arguments.extend(["--declared".into(), format!("1={}", revised.display())]);
    let (completed, record) = run(&directory, arguments);
    assert!(completed, "{record:#}");
    assert_eq!(record["unattributed_new_safe"], json!([]));
    let f = find(&record, "f");
    assert_eq!(f["review"], false);
    assert_eq!(
        f["attributed"][0]["declared"],
        revised.display().to_string()
    );

    // Ambiguous unmarked duplicate blocks must be refused fail-closed.
    let duplicate = directory.join("PREDICTION-dup.md");
    std::fs::write(
        &duplicate,
        "\
```measure-prediction
route corpus
move f Unknown -> Safe
```

```measure-prediction
route corpus
move g Unknown -> Safe
```
",
    )
    .unwrap();
    let output = directory.join("out-dup");
    std::fs::create_dir_all(&output).unwrap();
    let mut dup_args = vec!["chain".to_owned()];
    dup_args.extend(steps(&directory, &chain));
    dup_args.extend(["--declared".into(), format!("1={}", duplicate.display())]);
    let request = Request::new(
        "measure",
        dup_args,
        &directory,
        &output.canonicalize().unwrap(),
    );
    let invocation = invoke(Path::new(PLUGIN), &request).unwrap();
    let reason = support::failure(&invocation);
    assert!(
        reason.contains("unmarked duplicate"),
        "expected unmarked duplicate refusal, got: {reason}"
    );
}

#[test]
fn derived_unit_attribution_carries_source_label_and_sha() {
    let directory = scratch("chain-derived-unit");
    let mut step1_entry = entry(&[("f", "Unknown", "Safe"), ("g", "Unknown", "Safe")], &[]);
    step1_entry["unit_moves"] = json!([{"row": KEY, "verdict": ["Unknown", "Safe"]}]);
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: step1_entry,
            declared: None,
        },
        Step {
            before: R2,
            after: R3,
            entry: entry(&[], &[]),
            declared: None,
        },
    ];

    let pred_f = directory.join("PREDICTION-f.md");
    std::fs::write(
        &pred_f,
        "```measure-prediction\nroute corpus\nmove f Unknown -> Safe\n```\n",
    )
    .unwrap();
    let pred_g = directory.join("PREDICTION-g.md");
    std::fs::write(
        &pred_g,
        "```measure-prediction\nroute corpus\nmove g Unknown -> Safe\n```\n",
    )
    .unwrap();

    // When only one of the unit's two moved functions is attributed, the unit
    // stays unattributed (fail-closed).
    let mut partial_args = steps(&directory, &chain);
    partial_args.extend(["--declared".into(), format!("1={}", pred_f.display())]);
    let (completed, partial_record) = run(&directory, partial_args);
    assert!(!completed);
    let unit_row = rows(&partial_record)
        .iter()
        .find(|entry| entry["kind"] == "unit" && entry["row"] == json!(KEY))
        .expect("unit row");
    assert_eq!(unit_row["attributed"], json!([]));
    assert_eq!(unit_row["unattributed_in"], json!([1]));
    assert_eq!(unit_row["review"], true);

    // When every moved function in the unit is attributed, the derived unit
    // attribution carries each covering source's label, sha256, and covered
    // function rows.
    let mut full_args = steps(&directory, &chain);
    full_args.extend([
        "--declared".into(),
        format!("1={}", pred_f.display()),
        "--declared".into(),
        format!("1={}", pred_g.display()),
    ]);
    let (completed, full_record) = run(&directory, full_args);
    assert!(completed, "{full_record:#}");
    assert_eq!(full_record["unattributed_new_safe"], json!([]));
    let unit_row = rows(&full_record)
        .iter()
        .find(|entry| entry["kind"] == "unit" && entry["row"] == json!(KEY))
        .expect("unit row");
    assert_eq!(unit_row["review"], false);
    let attributed = unit_row["attributed"].as_array().unwrap();
    assert_eq!(attributed.len(), 2, "{attributed:#?}");
    assert_eq!(attributed[0]["step"], 1);
    assert_eq!(attributed[0]["declared"], pred_f.display().to_string());
    assert!(
        attributed[0]["sha256"]
            .as_str()
            .is_some_and(|sha| !sha.is_empty())
    );
    assert_eq!(
        attributed[0]["derived_from_function_rows"],
        json!([row("f")])
    );
    assert_eq!(attributed[1]["step"], 1);
    assert_eq!(attributed[1]["declared"], pred_g.display().to_string());
    assert!(
        attributed[1]["sha256"]
            .as_str()
            .is_some_and(|sha| !sha.is_empty())
    );
    assert_eq!(
        attributed[1]["derived_from_function_rows"],
        json!([row("g")])
    );
}

const NULL_KEY: &str = "lib::a.c::unit#0::c.null.deref.v1::lib";

fn null_row(function: &str) -> String {
    format!("{NULL_KEY}::{function}#0")
}

fn null_property_entry(
    moves: &[(&str, &str, &str, &str, &str)],
    totals_before: Value,
    totals_after: Value,
) -> Value {
    json!({
        "property": "c.null.deref.v1",
        "status": "complete",
        "incomplete_because": [],
        "totals": {
            "before": {"function_rows": 3, "function_status": totals_before},
            "after": {"function_rows": 3, "function_status": totals_after},
        },
        "function_rows": {"identical": 0, "environment_only": 0, "content_changed": 0,
                          "moved": moves.len(), "unmatched": 0},
        "status_deltas": {},
        "moves": moves.iter().map(|(f, b, a, chk_b, chk_a)| json!({
            "row": null_row(f),
            "property": "c.null.deref.v1",
            "status": [b, a],
            "combined": ["Unknown", "Unknown"],
            "checks_removed": [{"origin": "a.c:10", "kind": "dereference", "outcome": chk_b}],
            "checks_added": [{"origin": "a.c:10", "kind": "dereference", "outcome": chk_a}],
            "check_outcome_changes": [{"origin": "a.c:10", "kind": "dereference",
                                       "subject": "p", "before": chk_b, "after": chk_a}],
            "other_fields_changed": [],
        })).collect::<Vec<_>>(),
        "content_changes": [],
        "unmatched": [],
    })
}

#[test]
fn null_property_chain_reconciles_cancels_attributes_and_fails_closed_on_unattributed_safe() {
    let directory = scratch("chain-null-property");
    let mut step1_entry = entry(&[], &[]);
    step1_entry["properties"] = json!({
        "c.null.deref.v1": null_property_entry(
            &[
                ("nf", "Unknown", "Safe", "candidate", "proved"),
                ("nc", "Unknown", "Safe", "candidate", "proved"),
                ("nk", "Unknown", "Pending", "candidate", "held"),
            ],
            json!({"Safe": 0, "Unknown": 3}),
            json!({"Safe": 2, "Pending": 1, "Unknown": 0}),
        )
    });
    let mut step2_entry = entry(&[], &[]);
    step2_entry["properties"] = json!({
        "c.null.deref.v1": null_property_entry(
            &[
                ("nc", "Safe", "Unknown", "proved", "candidate"),
                ("nk", "Pending", "Safe", "held", "proved"),
            ],
            json!({"Safe": 2, "Pending": 1, "Unknown": 0}),
            json!({"Safe": 2, "Pending": 0, "Unknown": 1}),
        )
    });
    // Step 1 carries a custody-only declared check (`declared: true`,
    // `unpredicted: []`) with NO `properties["c.null.deref.v1"]`: it MUST NOT
    // attribute any NULL property move (fail-closed).
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: step1_entry,
            declared: Some(declared("custody-only/PREDICTION.md", &[])),
        },
        Step {
            before: R2,
            after: R3,
            entry: step2_entry,
            declared: None,
        },
    ];

    // 1. Without a NULL property prediction, every NULL `non-Safe -> Safe` move
    // is flagged in `unattributed_new_safe` and fails the chain run.
    let (completed, unattributed_record) = run(&directory, steps(&directory, &chain));
    assert!(!completed, "unattributed NULL new-Safe must fail the run");
    assert_eq!(unattributed_record["status"], "complete");
    let flagged: Vec<&str> = unattributed_record["unattributed_new_safe"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            assert_eq!(entry["property"], "c.null.deref.v1");
            assert_eq!(entry["formula"], "cx_unattributed_new_safe_is_reviewed");
            entry["row"].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        flagged,
        vec![null_row("nc"), null_row("nf"), null_row("nk")]
    );

    // 2. A custody-only `--declared` block naming the same function names MUST
    // NOT attribute `c.null.deref.v1` moves (fail-closed across properties).
    let custody_pred = directory.join("PREDICTION-custody-only.md");
    std::fs::write(
        &custody_pred,
        "\
```measure-prediction
route corpus
move nf Unknown -> Safe
move nc Unknown -> Safe
```
",
    )
    .unwrap();
    let mut custody_args = steps(&directory, &chain);
    custody_args.extend(["--declared".into(), format!("1={}", custody_pred.display())]);
    let (completed, still_unattributed) = run(&directory, custody_args);
    assert!(
        !completed,
        "custody-only prediction must not attribute c.null.deref.v1 moves"
    );
    assert_eq!(
        still_unattributed["unattributed_new_safe"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // 3. Property-scoped `--declared` blocks attribute every NULL move cleanly,
    // while preserving cancellation, cascade, check outcome evidence, and
    // per-property net status deltas.
    let pred1 = directory.join("PREDICTION-null-1.md");
    std::fs::write(
        &pred1,
        "\
```measure-prediction
route corpus
property c.null.deref.v1
move nf Unknown -> Safe
move nc Unknown -> Safe
move nk Unknown -> Pending
```
",
    )
    .unwrap();
    let pred2 = directory.join("PREDICTION-null-2.md");
    std::fs::write(
        &pred2,
        "\
```measure-prediction
route corpus
property c.null.deref.v1
move nc Safe -> Unknown
move nk Pending -> Safe
```
",
    )
    .unwrap();
    let mut full_args = steps(&directory, &chain);
    full_args.extend([
        "--declared".into(),
        format!("1={}", pred1.display()),
        "--declared".into(),
        format!("2={}", pred2.display()),
    ]);
    let (completed, clean_record) = run(&directory, full_args);
    assert!(completed, "{clean_record:#}");
    assert_eq!(clean_record["unattributed_new_safe"], json!([]));
    assert_eq!(clean_record["unattributed_moves"], json!([]));

    let find_null = |function: &str| {
        rows(&clean_record)
            .iter()
            .find(|entry| entry["row"] == json!(null_row(function)))
            .unwrap_or_else(|| panic!("no null row {function}"))
    };
    let nf = find_null("nf");
    assert_eq!(nf["property"], "c.null.deref.v1");
    assert_eq!(nf["verdicts"], json!(["Unknown", "Safe", "Safe"]));
    assert_eq!(nf["pattern"], "moved");
    assert_eq!(nf["review"], false);
    assert_eq!(
        nf["evidence"][0]["evidence"]["check_outcome_changes"][0]["before"],
        "candidate"
    );
    assert_eq!(
        nf["evidence"][0]["evidence"]["check_outcome_changes"][0]["after"],
        "proved"
    );

    // Cancellation across steps: Unknown -> Safe -> Unknown.
    let nc = find_null("nc");
    assert_eq!(nc["verdicts"], json!(["Unknown", "Safe", "Unknown"]));
    assert_eq!(nc["pattern"], "cancelled");
    assert_eq!(nc["moved_in"], json!([1, 2]));
    assert_eq!(nc["net"], json!(["Unknown", "Unknown"]));
    assert_eq!(nc["review"], false);

    // Cascade across steps: Unknown -> Pending -> Safe.
    let nk = find_null("nk");
    assert_eq!(nk["verdicts"], json!(["Unknown", "Pending", "Safe"]));
    assert_eq!(nk["pattern"], "cascade");
    assert_eq!(nk["new_safe_in"], json!([2]));
    assert_eq!(nk["review"], false);

    let prop_summary =
        &clean_record["segments"][0]["routes"]["corpus"]["properties"]["c.null.deref.v1"];
    assert_eq!(
        prop_summary["net_status_delta"],
        json!({"Pending": 0, "Safe": 2, "Unknown": -2})
    );
    assert_eq!(
        prop_summary["counts"],
        json!({"cancelled": 1, "cascade": 1, "moved": 1})
    );
}

#[test]
fn measured_side_directories_reconcile_null_jsonl_and_fail_closed() {
    let directory = scratch("chain-runs-null");
    let sides: Vec<PathBuf> = ["a", "b", "c"]
        .iter()
        .map(|name| directory.join("sides").join(name))
        .collect();
    let units = before_units();
    let null_doc = |verdict: &str, outcome: &str| {
        format!(
            "{}\n",
            json!({
                "library": "lib",
                "file": "a.c",
                "function": "f",
                "custody": "Unknown",
                "combined": "Unknown",
                "null": {
                    "property": "c.null.deref.v1",
                    "verdict": verdict,
                    "checks": [{
                        "id": 0,
                        "origin": "a.c:12",
                        "kind": "member-access",
                        "line": 12,
                        "subject": "ptr",
                        "outcome": outcome,
                    }],
                },
            })
        )
    };
    let null_states = [
        ("Unknown", "candidate"),
        ("Safe", "proved"),
        ("Safe", "proved"),
    ];
    for ((side, (verdict, outcome)), revision) in
        sides.iter().zip(null_states).zip(["r1", "r2", "r3"])
    {
        std::fs::create_dir_all(side).unwrap();
        write_route(side, "slice", &units, Some(revision));
        std::fs::write(
            side.join("slice").join("slice-null.jsonl"),
            null_doc(verdict, outcome),
        )
        .unwrap();
        write(side, "run.json", &run_json(side, revision));
    }

    let base_args = vec![
        "--runs".into(),
        sides[0].display().to_string(),
        sides[1].display().to_string(),
        "--runs".into(),
        sides[1].display().to_string(),
        sides[2].display().to_string(),
    ];

    // Unattributed NULL Unknown -> Safe fails the chain run.
    let (completed, unattributed) = run(&directory, base_args.clone());
    assert!(!completed, "unattributed NULL move from --runs must fail");
    assert_eq!(unattributed["status"], "complete");
    let expected_key = "lib::a.c::unit#0::c.null.deref.v1::lib::f#0";
    assert_eq!(
        unattributed["unattributed_new_safe"][0]["row"],
        expected_key
    );
    assert_eq!(
        unattributed["unattributed_new_safe"][0]["property"],
        "c.null.deref.v1"
    );

    // Attributing it via `--declared` with `property c.null.deref.v1` succeeds.
    let pred = directory.join("PREDICTION-slice-null.md");
    std::fs::write(
        &pred,
        "```measure-prediction\nroute slice\nproperty c.null.deref.v1\nmove f Unknown -> Safe\n```\n",
    )
    .unwrap();
    let mut attributed_args = base_args;
    attributed_args.extend(["--declared".into(), format!("1={}", pred.display())]);
    let (completed, attributed) = run(&directory, attributed_args);
    assert!(completed, "{attributed:#}");
    assert_eq!(attributed["unattributed_new_safe"], json!([]));
    let row = attributed["segments"][0]["routes"]["slice"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["row"] == json!(expected_key))
        .expect("reconciled NULL row");
    assert_eq!(row["verdicts"], json!(["Unknown", "Safe", "Safe"]));
    assert_eq!(row["review"], false);
    assert_eq!(
        row["evidence"][0]["evidence"]["check_outcome_changes"],
        json!([{
            "origin": "a.c:12",
            "kind": "member-access",
            "subject": "ptr",
            "before": "candidate",
            "after": "proved",
        }])
    );
}

#[test]
fn shared_tip_record_chains_with_reversed_step_and_fails_closed_on_unattributed_safe() {
    let directory = scratch("chain-shared-tip-reversed");
    let prev = R1;
    let common = R2;
    let tip = R3;

    // Step 1 (`prev->tip`):
    // - f: Unknown -> Safe
    // - g: Unknown -> Safe
    // - h: unchanged (Unknown)
    // - nh (c.null.deref.v1): unchanged (Unknown)
    let mut prev_to_tip = entry(&[("f", "Unknown", "Safe"), ("g", "Unknown", "Safe")], &[]);
    prev_to_tip["totals"] = json!({
        "before": {"function_status": {"Safe": 0, "Unknown": 4}},
        "after": {"function_status": {"Safe": 2, "Unknown": 2}},
    });
    prev_to_tip["status_deltas"] = json!({"Safe": 2, "Unknown": -2});
    prev_to_tip["properties"] = json!({
        "c.null.deref.v1": null_property_entry(
            &[],
            json!({"Safe": 0, "Unknown": 1}),
            json!({"Safe": 0, "Unknown": 1}),
        )
    });

    // Step 2 stored forward (`common->tip`):
    // - g: Unknown -> Safe  (reversed `tip->common`: Safe -> Unknown => cancels with step 1!)
    // - h: Safe -> Unknown  (reversed `tip->common`: Unknown -> Safe => new Safe in step 2!)
    // - e: content change   (reversed `tip->common`: leaves_added/removed & deps swap!)
    // - nh (c.null.deref.v1): Safe -> Unknown (proved -> candidate)
    //   (reversed `tip->common`: Unknown -> Safe with candidate -> proved!)
    let mut common_to_tip = entry(
        &[("g", "Unknown", "Safe"), ("h", "Safe", "Unknown")],
        &[("e", "Unknown")],
    );
    common_to_tip["totals"] = json!({
        "before": {"function_status": {"Safe": 2, "Unknown": 2}},
        "after": {"function_status": {"Safe": 2, "Unknown": 2}},
    });
    common_to_tip["status_deltas"] = json!({"Safe": 0, "Unknown": 0});
    common_to_tip["properties"] = json!({
        "c.null.deref.v1": null_property_entry(
            &[("nh", "Safe", "Unknown", "proved", "candidate")],
            json!({"Safe": 1, "Unknown": 0}),
            json!({"Safe": 0, "Unknown": 1}),
        )
    });

    // One native-comparison record comparing both `prev->tip` and `common->tip`,
    // with a forward declared check on `common->tip` that MUST NOT auto-attribute
    // the reversed `tip->common` step (fail-closed).
    let shared_tip_record = json!({
        "schema": "quirin-native-comparison/1",
        "tool": {"name": "quirin-audit-measure", "version": "0.1.0", "sha256": "tool"},
        "status": "complete",
        "sides": {
            "prev": side(prev.0, prev.1, prev.2),
            "common": side(common.0, common.1, common.2),
            "tip": side(tip.0, tip.1, tip.2),
        },
        "comparisons": [
            {"comparison": "prev->tip", "before": "prev", "after": "tip",
             "routes": {"corpus": prev_to_tip}},
            {"comparison": "common->tip", "before": "common", "after": "tip",
             "routes": {"corpus": common_to_tip}},
        ],
        "declared": {
            "comparison": "common->tip",
            "path": "forward-common-to-tip/PREDICTION.md",
            "sha256": "fwd",
            "result": "match",
            "routes": {
                "corpus": {
                    "declared": true,
                    "result": "match",
                    "missing": [],
                    "delta_mismatches": [],
                    "unpredicted": [],
                    "properties": {
                        "c.null.deref.v1": {
                            "declared": true,
                            "result": "match",
                            "missing": [],
                            "delta_mismatches": [],
                            "unpredicted": [],
                        }
                    }
                }
            }
        }
    });
    let record_path = write(&directory, "shared-tip.json", &shared_tip_record);
    let base_args = vec![
        "--step".into(),
        format!("{}#prev->tip", record_path.display()),
        "--step".into(),
        format!("{}#common->tip~", record_path.display()),
    ];

    // 1. Without explicit predictions for step 1 and reversed step 2, the link
    // joins cleanly on the shared `tip` side, but every new Safe (including `h`
    // and `nh` produced by reversing `common->tip`) is flagged fail-closed.
    let (completed, unattributed) = run(&directory, base_args.clone());
    assert!(
        !completed,
        "unattributed new Safe in reversed step must fail"
    );
    assert_eq!(unattributed["status"], "complete");
    assert_eq!(unattributed["links"][0]["joined"], true);
    assert_eq!(unattributed["steps"][1]["comparison"], "tip->common");
    assert_eq!(
        unattributed["steps"][1]["source"]["comparison"],
        "common->tip"
    );
    assert_eq!(unattributed["steps"][1]["source"]["reversed"], true);
    assert_eq!(
        unattributed["steps"][1]["declared"],
        Value::Null,
        "forward declared check must not be inherited by reversed step"
    );
    let flagged: Vec<&str> = unattributed["unattributed_new_safe"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["row"].as_str().unwrap())
        .collect();
    assert!(flagged.contains(&row("f").as_str()), "{flagged:?}");
    assert!(flagged.contains(&row("g").as_str()), "{flagged:?}");
    assert!(flagged.contains(&row("h").as_str()), "{flagged:?}");
    assert!(flagged.contains(&null_row("nh").as_str()), "{flagged:?}");

    // 2. Providing predictions for step 1 (`prev->tip`) and reversed step 2
    // (`tip->common`) discharges every new Safe and reconciles `prev -> tip -> common`.
    let pred1 = directory.join("PREDICTION-step1.md");
    std::fs::write(
        &pred1,
        "```measure-prediction\nroute corpus\nmove f Unknown -> Safe\nmove g Unknown -> Safe\n```\n",
    )
    .unwrap();
    let pred2 = directory.join("PREDICTION-step2-reversed.md");
    std::fs::write(
        &pred2,
        "\
```measure-prediction
route corpus
move g Safe -> Unknown
move h Unknown -> Safe
property c.null.deref.v1
move nh Unknown -> Safe
```
",
    )
    .unwrap();
    let mut full_args = base_args;
    full_args.extend([
        "--declared".into(),
        format!("1={}", pred1.display()),
        "--declared".into(),
        format!("2={}", pred2.display()),
    ]);
    let (completed, chained) = run(&directory, full_args);
    assert!(completed, "{chained:#}");
    assert_eq!(chained["status"], "complete");
    assert_eq!(chained["unattributed_new_safe"], json!([]));
    assert_eq!(chained["unattributed_moves"], json!([]));

    // Points are prev -> tip -> common.
    let points = chained["segments"][0]["points"].as_array().unwrap();
    assert_eq!(points[0]["side"], "prev");
    assert_eq!(points[1]["side"], "tip");
    assert_eq!(points[2]["side"], "common");

    // f: Unknown -> Safe -> Safe (moved).
    let f = find(&chained, "f");
    assert_eq!(f["verdicts"], json!(["Unknown", "Safe", "Safe"]));
    assert_eq!(f["pattern"], "moved");
    assert_eq!(f["net"], json!(["Unknown", "Safe"]));

    // g: Unknown -> Safe -> Unknown (cancelled across shared tip).
    let g = find(&chained, "g");
    assert_eq!(g["verdicts"], json!(["Unknown", "Safe", "Unknown"]));
    assert_eq!(g["pattern"], "cancelled");
    assert_eq!(g["moved_in"], json!([1, 2]));
    assert_eq!(g["net"], json!(["Unknown", "Unknown"]));

    // h: Unknown -> Unknown -> Safe (new Safe from reversed step 2).
    let h = find(&chained, "h");
    assert_eq!(h["verdicts"], json!(["Unknown", "Unknown", "Safe"]));
    assert_eq!(h["pattern"], "moved");
    assert_eq!(h["new_safe_in"], json!([2]));
    assert_eq!(h["review"], false);

    // e: evidence-only in reversed step 2 has leaves_removed/leaves_added and
    // contract_dependencies swapped relative to forward `common->tip`.
    let e = find(&chained, "e");
    assert_eq!(e["pattern"], "evidence-only");
    assert_eq!(
        e["evidence"][0]["evidence"]["leaves_removed"],
        json!([{"category": "unsupported", "description": "x"}])
    );
    assert_eq!(e["evidence"][0]["evidence"]["leaves_added"], json!([]));
    assert_eq!(
        e["evidence"][0]["evidence"]["contract_dependencies"]["declarations"]["removed"],
        json!(["\"calloc\""])
    );

    // Secondary property `c.null.deref.v1`: `nh` reversed to Unknown -> Safe
    // with check outcome change `candidate -> proved`.
    let nh = rows(&chained)
        .iter()
        .find(|entry| entry["row"] == json!(null_row("nh")))
        .expect("reconciled null row nh");
    assert_eq!(nh["verdicts"], json!(["Unknown", "Unknown", "Safe"]));
    assert_eq!(nh["new_safe_in"], json!([2]));
    assert_eq!(nh["review"], false);
    assert_eq!(
        nh["evidence"][0]["evidence"]["check_outcome_changes"][0]["before"],
        "candidate"
    );
    assert_eq!(
        nh["evidence"][0]["evidence"]["check_outcome_changes"][0]["after"],
        "proved"
    );

    // Net status delta is `common - prev` (both primary custody and NULL).
    let route = &chained["segments"][0]["routes"]["corpus"];
    assert_eq!(route["net_status_delta"], json!({"Safe": 2, "Unknown": -2}));
    assert_eq!(
        route["properties"]["c.null.deref.v1"]["net_status_delta"],
        json!({"Safe": 1, "Unknown": -1})
    );
}

#[test]
fn reversed_step_refuses_differing_tip_and_matches_direct_comparison() {
    // 1. Fail-closed control: two records with differing tips refuse to join
    // when the second step is reversed.
    let directory = scratch("chain-reversed-broken-tip");
    let rec1 = write(
        &directory,
        "rec1.json",
        &record(&Step {
            before: R1,
            after: R3,
            entry: entry(&[("f", "Unknown", "Safe")], &[]),
            declared: None,
        }),
    );
    let rec2 = write(
        &directory,
        "rec2.json",
        &record(&Step {
            before: R2,
            after: R4,
            entry: entry(&[("f", "Unknown", "Safe")], &[]),
            declared: None,
        }),
    );
    let (completed, refused) = run(
        &directory,
        vec![
            "--step".into(),
            format!("{}#base->tip", rec1.display()),
            "--step".into(),
            format!("{}#base->tip~", rec2.display()),
        ],
    );
    assert!(!completed);
    assert_eq!(refused["status"], "refused");
    assert!(
        refused_formulas(&refused, 0).contains(&"cx_refuse_revision".to_owned()),
        "{:?}",
        refused_formulas(&refused, 0)
    );
    assert_eq!(refused["segments"].as_array().unwrap().len(), 2);

    // 2. Exact parity: reversing `compare::rows(common, tip)` matches
    // `compare::rows(tip, common)` directly.
    let side_dir = scratch("chain-reversed-compare-parity");
    let common_dir = side_dir.join("common");
    let tip_dir = side_dir.join("tip");
    std::fs::create_dir_all(&common_dir).unwrap();
    std::fs::create_dir_all(&tip_dir).unwrap();
    write_route(&common_dir, "slice", &before_units(), Some("r2"));
    write_route(&tip_dir, "slice", &after_units(), Some("r3"));
    let common_rows = quirin_audit_plugin_measure::rows::read(
        &common_dir.join("slice").join("resource-diagnostics.json"),
        false,
    )
    .unwrap();
    let tip_rows = quirin_audit_plugin_measure::rows::read(
        &tip_dir.join("slice").join("resource-diagnostics.json"),
        false,
    )
    .unwrap();
    let (mut fwd, _) = quirin_audit_plugin_measure::compare::rows(&common_rows, &tip_rows);
    fwd["status_deltas"] = json!(quirin_audit_plugin_measure::compare::deltas(
        &common_rows,
        &tip_rows
    ));
    let (mut direct_rev, _) = quirin_audit_plugin_measure::compare::rows(&tip_rows, &common_rows);
    direct_rev["status_deltas"] = json!(quirin_audit_plugin_measure::compare::deltas(
        &tip_rows,
        &common_rows
    ));
    assert_eq!(
        quirin_audit_plugin_measure::chain::reverse_route_entry(&fwd),
        direct_rev
    );
}

#[test]
fn figure_checkpoints_surface_intra_step_cancellations_without_bridging() {
    let directory = scratch("chain-figure-checkpoints");

    // Step 1 (`r1 -> r2`): net zero move on custody totals `{Safe: 1, Unknown: 3}`,
    // so `purge` and `destroy_all` (which moved Unknown -> Safe and back inside
    // step 1) are invisible to step 1 alone.
    let mut step1_entry = entry(&[], &[]);
    step1_entry["totals"] = json!({
        "before": {"function_status": {"Safe": 1, "Unknown": 3}},
        "after": {"function_status": {"Safe": 1, "Unknown": 3}},
    });
    let mut step2_entry = entry(&[], &[]);
    step2_entry["totals"] = json!({
        "before": {"function_status": {"Safe": 1, "Unknown": 3}},
        "after": {"function_status": {"Safe": 2, "Unknown": 2}},
    });
    step2_entry["moves"] = json!([
        {"row": row("kept"), "status": ["Unknown", "Safe"],
         "leaves_added": [], "leaves_removed": [], "other_fields_changed": []}
    ]);
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: step1_entry,
            declared: None,
        },
        Step {
            before: R2,
            after: R3,
            entry: step2_entry,
            declared: Some(declared("step2/PREDICTION.md", &[])),
        },
    ];

    // Two unjoined landing records measured on DIFFERENT revisions, bundles,
    // and analyzer binaries (would refuse `link`), but with EQUAL inputs `d1`:
    // - cp1 (`before` matches step 1 before): moves `purge` and `destroy_all` Unknown -> Safe.
    // - cp2 (`after` matches step 1 after): moves `purge` and `destroy_all` Safe -> Unknown.
    let mut cp1_entry = entry(
        &[
            ("purge", "Unknown", "Safe"),
            ("destroy_all", "Unknown", "Safe"),
        ],
        &[],
    );
    cp1_entry["totals"] = json!({
        "before": {"function_status": {"Safe": 1, "Unknown": 3}},
        "after": {"function_status": {"Safe": 3, "Unknown": 1}},
    });
    let cp1_path = write(
        &directory,
        "cp1.json",
        &record(&Step {
            before: ("other-a", "cb-a", "d1"),
            after: ("other-b", "cb-b", "d1"),
            entry: cp1_entry,
            declared: None,
        }),
    );

    let mut cp2_entry = entry(
        &[
            ("purge", "Safe", "Unknown"),
            ("destroy_all", "Safe", "Unknown"),
        ],
        &[],
    );
    cp2_entry["totals"] = json!({
        "before": {"function_status": {"Safe": 3, "Unknown": 1}},
        "after": {"function_status": {"Safe": 1, "Unknown": 3}},
    });
    let cp2_path = write(
        &directory,
        "cp2.json",
        &record(&Step {
            before: ("other-c", "cb-c", "d1"),
            after: ("other-d", "cb-d", "d1"),
            entry: cp2_entry,
            declared: None,
        }),
    );

    // An unplaced checkpoint with differing inputs (`d9`) must not be placed.
    let mut bad_inputs_entry = entry(&[("spurious", "Unknown", "Safe")], &[]);
    bad_inputs_entry["totals"] = json!({
        "before": {"function_status": {"Safe": 1, "Unknown": 3}},
        "after": {"function_status": {"Safe": 2, "Unknown": 2}},
    });
    let cp_bad_inputs = write(
        &directory,
        "cp-bad-inputs.json",
        &record(&Step {
            before: ("other-e", "cb-e", "d9"),
            after: ("other-f", "cb-f", "d9"),
            entry: bad_inputs_entry,
            declared: None,
        }),
    );

    let mut args = steps(&directory, &chain);
    args.extend([
        "--checkpoint".into(),
        cp1_path.display().to_string(),
        "--checkpoint".into(),
        cp2_path.display().to_string(),
        "--checkpoint".into(),
        cp_bad_inputs.display().to_string(),
    ]);
    let (completed, chained) = run(&directory, args);
    assert!(completed, "{chained:#}");
    assert_eq!(chained["status"], "complete");
    assert_eq!(chained["steps"].as_array().unwrap().len(), 2);
    assert_eq!(chained["links"].as_array().unwrap().len(), 1);
    assert_eq!(chained["links"][0]["joined"], true);

    let cps = chained["checkpoints"].as_array().unwrap();
    assert_eq!(cps.len(), 3);
    assert_eq!(cps[0]["placed"], true);
    assert_eq!(cps[0]["placements"][0]["step"], 1);
    assert_eq!(cps[0]["placements"][0]["anchor"], "before");
    assert_eq!(cps[1]["placed"], true);
    assert_eq!(cps[1]["placements"][0]["step"], 1);
    assert_eq!(cps[1]["placements"][0]["anchor"], "after");
    assert_eq!(cps[2]["placed"], false);
    assert_eq!(cps[2]["unplaced_reasons"][0]["reason"], "inputs-differ");

    let cancels = chained["intra_step_cancellations"].as_array().unwrap();
    for fn_name in ["purge", "destroy_all"] {
        let entry = cancels
            .iter()
            .find(|c| c["step"] == 1 && c["row"] == json!(row(fn_name)))
            .unwrap_or_else(|| {
                panic!("expected intra-step cancellation for {fn_name}: {cancels:#?}")
            });
        assert_eq!(entry["step_listed"], false);
        assert_eq!(entry["step_verdicts"], json!(["Unknown", "Unknown"]));
        assert_eq!(entry["checkpoint_verdicts"], json!(["Safe"]));
        assert_eq!(entry["cancelled"], true);
        assert_eq!(entry["complete_cancellation_pair"], true);
        assert_eq!(
            entry["observed_in_checkpoints"].as_array().unwrap().len(),
            2
        );
    }
    assert!(
        !cancels.iter().any(|c| c["row"] == json!(row("spurious"))),
        "unplaced checkpoint must never surface cancellations"
    );
}

#[test]
fn figure_checkpoints_never_bridge_a_broken_step_link() {
    let directory = scratch("chain-checkpoints-no-bridge");

    let mut step1_entry = entry(&[("f", "Unknown", "Safe")], &[]);
    step1_entry["totals"] = json!({
        "before": {"function_status": {"Safe": 1, "Unknown": 2}},
        "after": {"function_status": {"Safe": 2, "Unknown": 1}},
    });
    let mut step2_entry = entry(&[("f", "Safe", "Unknown")], &[]);
    step2_entry["totals"] = json!({
        "before": {"function_status": {"Safe": 2, "Unknown": 1}},
        "after": {"function_status": {"Safe": 1, "Unknown": 2}},
    });
    // Broken link between step 1 (`r2`) and step 2 (`rX`).
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: step1_entry,
            declared: Some(declared("c/PREDICTION.md", &[])),
        },
        Step {
            before: ("rX", "c2", "d1"),
            after: R3,
            entry: step2_entry,
            declared: Some(declared("c/PREDICTION.md", &[])),
        },
    ];

    // Even a checkpoint whose sides literally span `r2 -> rX` with matching
    // inputs and totals MUST NOT bridge the broken link.
    let mut bridge_entry = entry(&[], &[]);
    bridge_entry["totals"] = json!({
        "before": {"function_status": {"Safe": 2, "Unknown": 1}},
        "after": {"function_status": {"Safe": 2, "Unknown": 1}},
    });
    let cp_path = write(
        &directory,
        "bridge-attempt.json",
        &record(&Step {
            before: R2,
            after: ("rX", "c2", "d1"),
            entry: bridge_entry,
            declared: None,
        }),
    );

    let mut args = steps(&directory, &chain);
    args.extend(["--checkpoint".into(), cp_path.display().to_string()]);
    let (completed, refused) = run(&directory, args);
    assert!(!completed, "broken link must remain failed");
    assert_eq!(refused["status"], "refused");
    assert!(
        refused_formulas(&refused, 0).contains(&"cx_refuse_revision".to_owned()),
        "{:?}",
        refused_formulas(&refused, 0)
    );
    assert_eq!(refused["segments"].as_array().unwrap().len(), 2);
}

#[test]
fn malformed_or_unreadable_checkpoint_refuses_fail_closed() {
    let directory = scratch("chain-checkpoint-refusal");
    let chain = [
        Step {
            before: R1,
            after: R2,
            entry: entry(&[], &[]),
            declared: None,
        },
        Step {
            before: R2,
            after: R3,
            entry: entry(&[], &[]),
            declared: None,
        },
    ];

    let bad_json = directory.join("not-json.json");
    std::fs::write(&bad_json, "{not valid json").unwrap();
    let wrong_schema = write(
        &directory,
        "wrong-schema.json",
        &json!({"schema": "other-schema/1"}),
    );
    let missing = directory.join("does-not-exist.json");

    for (label, arg) in [
        ("missing", missing.display().to_string()),
        ("bad-json", bad_json.display().to_string()),
        ("wrong-schema", wrong_schema.display().to_string()),
        (
            "malformed-selector",
            format!("{}#badlabel", wrong_schema.display()),
        ),
    ] {
        let output = directory.join(format!("out-{label}"));
        std::fs::create_dir_all(&output).unwrap();
        let mut all = vec!["chain".to_owned()];
        all.extend(steps(&directory, &chain));
        all.extend(["--checkpoint".into(), arg]);
        let request = Request::new("measure", all, &directory, &output.canonicalize().unwrap());
        let invocation = invoke(Path::new(PLUGIN), &request).unwrap();
        let reason = support::failure(&invocation);
        assert!(
            !reason.is_empty(),
            "expected fail-closed refusal for {label}"
        );
    }
}
