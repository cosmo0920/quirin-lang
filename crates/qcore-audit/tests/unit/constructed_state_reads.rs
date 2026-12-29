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

//! Card OP-STATE-FOLD-PER-ROW-READS (gateway rule 14e): the run's fold
//! demotes the rows that read a constructor's stated state, over units
//! projected as the audit projects them.

use super::*;

/// `op_constructors.qv` of the gateway's tests: `c_op_new` states `op.type`
/// and an absent `op.op_cb`, `c_op_destroy` reads both, `c_free` neither.
fn environment() -> ResourceContracts {
    qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
        "op_constructors.qv".to_owned(),
        include_str!("../../../qcore-c-gateway/tests/fixtures/contracts/op_constructors.qv")
            .to_owned(),
    )]))
    .expect("the fixture contracts load")
}

const PRELUDE: &str = "\
struct item { int x; };
typedef int (*op_cb_t)(void *rk, void *rkq, void *rko);
struct op { int type; op_cb_t op_cb; struct item *payload; };
struct item *c_item_new(int n);
void c_free(void *p);
struct op *c_op_new(int type);
struct op *c_op_req(int type);
struct op *c_op_new_cb(int type, op_cb_t cb);
void c_op_destroy(struct op *rko);
";

/// Another unit whose store the state cannot survive.
const OPENS_CALLBACK: &str = "void set_any(struct op *o, void *f) { o->op_cb = f; }";
const OPENS_TYPE: &str = "void retype(struct op *o) { o->type = 1; }";
const OPENS_NOTHING: &str = "int nothing(void) { return 0; }";

/// The rows of `source`'s unit before the fold.
fn projected(source: &str, other: &str) -> crate::report::AuditReport {
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, enumerate_source_definitions};
    let contracts = environment();
    let mut report = crate::report::AuditReport::new("test");
    let mut counts = crate::projection::AuditCounts::default();
    for (file, body) in [("a.c", source), ("b.c", other)] {
        let text = format!("{PRELUDE}{body}\n");
        let unit = C11TranslationUnit {
            source: &text,
            ..Default::default()
        };
        let inventory = enumerate_source_definitions(&unit);
        crate::projection::project_unit_into(
            "l",
            file,
            &unit,
            &inventory,
            &contracts,
            &mut report,
            &mut counts,
            &mut String::new(),
        )
        .expect("projects");
    }
    report
}

fn function<'a>(report: &'a crate::report::AuditReport, name: &str) -> &'a Value {
    report.unit_rows()[0]["functions"]
        .as_array()
        .expect("functions")
        .iter()
        .find(|row| row["function"] == name)
        .unwrap_or_else(|| panic!("no row of `{name}`"))
}

/// `name`'s verdict in `source` before and after the fold beside `other`, and
/// its recorded reads.
fn verdicts(source: &str, name: &str, other: &str) -> (String, String, Value) {
    let mut report = projected(source, other);
    let row = function(&report, name);
    let before = row["status"].as_str().unwrap().to_owned();
    let reads = row["contract_dependencies"][crate::contract_dependencies::STATE_READS_KEY].clone();
    report.fold_callback_members(&environment());
    let after = function(&report, name)["status"]
        .as_str()
        .unwrap()
        .to_owned();
    (before, after, reads)
}

/// A read of `op.type` decided over `values` under the destroy's mask.
fn typed(declaration: &str, values: &[i64]) -> Value {
    json!({"declaration": declaration, "member": "op.type",
           "decided": {"values": values, "mask": 256}})
}

fn read(declaration: &str, member: Option<&str>) -> Value {
    json!({"declaration": declaration, "member": member})
}

/// Every row here is `Safe` alone; the fold keeps it beside a unit exactly
/// when it read no state that unit's store voids.
#[test]
fn the_fold_demotes_exactly_the_rows_that_read_an_open_state() {
    if !super::tests::clang_available() {
        return;
    }
    let callback = || read("c_op_new", Some("op.op_cb"));
    let discriminant = || typed("c_op_new", &[1]);
    // (what, source, function, reads, demoted by an open callback / type)
    let cases: Vec<(&str, &str, &str, Value, bool, bool)> = vec![
        (
            "a row that hands the op on reads no state",
            "void handed(void) { struct op *o = c_op_new(2); o->payload = 0; c_free(o); }",
            "handed",
            json!([]),
            false,
            false,
        ),
        (
            "the destroy reads the callback",
            "void direct(void) { struct op *o = c_op_new(2); c_op_destroy(o); }",
            "direct",
            json!([callback()]),
            true,
            false,
        ),
        (
            "through an alias",
            "void alias(void) { struct op *o = c_op_new(2); struct op *q = o; c_op_destroy(q); }",
            "alias",
            json!([callback()]),
            true,
            false,
        ),
        (
            "on one branch",
            "void branch(int n) { struct op *o = c_op_new(2); \
             if (n) { c_op_destroy(o); } else { c_free(o); } }",
            "branch",
            json!([callback()]),
            true,
            false,
        ),
        (
            "a linked member's arm reads the discriminant too",
            "void arm(int n) { struct item *it; struct op *o; it = c_item_new(n); \
             if (!it) { return; } o = c_op_new(1); o->payload = it; c_op_destroy(o); }",
            "arm",
            json!([callback(), discriminant()]),
            true,
            true,
        ),
        (
            "through a helper's summary, naming the constructor itself or not",
            "static void cycle(void) { struct op *o = c_op_new(2); c_op_destroy(o); }\n\
             void helped(void) { cycle(); }",
            "helped",
            json!([callback()]),
            true,
            false,
        ),
        (
            "through a helper two calls down, beside an op it hands on",
            "static void cycle(void) { struct op *o = c_op_new(2); c_op_destroy(o); }\n\
             static void middle(void) { cycle(); }\n\
             void both(void) { struct op *o = c_op_new(3); middle(); c_free(o); }",
            "both",
            json!([callback()]),
            true,
            false,
        ),
        (
            "through a registered callback's body",
            "static int serve(void *rk, void *rkq, void *rko) \
             { struct op *o = c_op_new(2); c_op_destroy(o); return 0; }\n\
             void registered(void) { struct op *o = c_op_new_cb(2, serve); c_op_destroy(o); }",
            "registered",
            json!([callback(), read("c_op_new_cb", Some("op.op_cb"))]),
            true,
            false,
        ),
        (
            "an owned member moved out reads every stated member",
            "void moved(void) { struct op *o; struct item *p; o = c_op_req(1); if (!o) return; \
             p = o->payload; o->payload = 0; c_free(o); c_free(p); }",
            "moved",
            json!([read("c_op_req", None)]),
            true,
            true,
        ),
    ];
    for (what, source, name, reads, by_callback, by_type) in cases {
        for (other, demoted) in [
            (OPENS_NOTHING, false),
            (OPENS_CALLBACK, by_callback),
            (OPENS_TYPE, by_type),
        ] {
            let (before, after, recorded) = verdicts(source, name, other);
            assert_eq!(before, "Safe", "{what}: {other}");
            assert_eq!(recorded, reads, "{what}");
            let expected = if demoted { "Unknown" } else { "Safe" };
            assert_eq!(after, expected, "{what}: {other}");
        }
    }
}

/// The configured routes project a prepared unit, through another entry: its
/// rows publish the same reads.
#[test]
fn a_prepared_unit_publishes_the_same_reads() {
    use crate::compile_db::{CompileEntry, EffectiveInput, compile_task_identity};
    use qcore_c_gateway::ClangIdentity;
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
    if !super::tests::clang_available() {
        return;
    }
    let source = "void handed(void) { struct op *o = c_op_new(2); c_free(o); }\n\
         void direct(void) { struct op *o = c_op_new(2); c_op_destroy(o); }\n\
         void arm(int n) { struct item *it; struct op *o; it = c_item_new(n); \
         if (!it) { return; } o = c_op_new(1); o->payload = it; c_op_destroy(o); }";
    let plain = projected(source, OPENS_NOTHING);
    let text = format!("{PRELUDE}{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let compiler = ClangIdentity::capture().expect("a compiler");
    let root = std::env::temp_dir();
    let entry = CompileEntry {
        directory: root.clone(),
        command: format!("\"{}\" -std=c11 -c unit.c", compiler.program()),
        file: root.join("unit.c"),
    };
    let prepared = prepare_translation_unit(&unit);
    let input = EffectiveInput::Accepted(prepared.preprocessed_source().expect("preprocesses"));
    let identity = compile_task_identity(&entry, &unit, input, &compiler, BTreeMap::new())
        .expect("an identity");
    let mut configured = crate::report::AuditReport::new("test");
    crate::projection::project_prepared_unit_into(
        "l",
        "a.c",
        &prepared,
        &environment(),
        crate::projection::PreparedAuditCertificateContext {
            compile_task_identity: &identity,
            source_profile_sha256: &"0".repeat(64),
        },
        &mut configured,
        &mut crate::projection::AuditCounts::default(),
        &mut String::new(),
    )
    .expect("projects");
    for (name, reads) in [("handed", 0), ("direct", 1), ("arm", 1)] {
        let list = |report| {
            function(report, name)["contract_dependencies"]
                [crate::contract_dependencies::STATE_READS_KEY]
                .clone()
        };
        assert_eq!(list(&configured), list(&plain), "{name}");
        assert!(
            list(&configured).as_array().unwrap().len() >= reads,
            "{name}"
        );
    }
}

/// A discriminant read stands only while no other unit's flag or rewrite
/// takes it to a value the row did not decide over; a row that read no
/// discriminant is unaffected.
#[test]
fn another_units_rewrite_demotes_the_rows_that_decided_without_it() {
    if !super::tests::clang_available() {
        return;
    }
    let serve = |from: i64, to: i64| {
        format!(
            "void serve(struct op *o) {{ switch (o->type) {{ case {from}: o->type = {to}; break; \
             default: break; }} }}"
        )
    };
    let arm = "void arm(int n) { struct item *it; struct op *o; it = c_item_new(n); \
               if (!it) { return; } o = c_op_new(1); o->payload = it; c_op_destroy(o); }";
    let direct = "void direct(void) { struct op *o = c_op_new(1); c_op_destroy(o); }";
    for (other, demoted) in [
        (serve(1, 4), true),
        (serve(3, 1), false),
        (
            format!("{}\n{}", serve(1, 1), "int more(void) { return 0; }"),
            false,
        ),
        // The destroy clears bit 256 before it compares; it does not clear 4.
        (
            "void mark(struct op *o) { o->type |= 256; }".to_owned(),
            false,
        ),
        ("void mark(struct op *o) { o->type |= 4; }".to_owned(), true),
    ] {
        let (before, after, _) = verdicts(arm, "arm", &other);
        assert_eq!(before, "Safe", "{other}");
        assert_eq!(after == "Unknown", demoted, "{other}: {after}");
        let (_, after, _) = verdicts(direct, "direct", &other);
        assert_eq!(after, "Safe", "{other}");
    }
}

/// A row with no list (an older report, a checkpoint) or a list that does not
/// read is demoted as before the card.
#[test]
fn a_row_with_no_readable_list_read_everything() {
    if !super::tests::clang_available() {
        return;
    }
    let source = "void handed(void) { struct op *o = c_op_new(2); c_free(o); }";
    for (list, expected) in [
        (Some(json!([])), "Safe"),
        (None, "Unknown"),
        (Some(Value::Null), "Unknown"),
        (Some(json!("none")), "Unknown"),
        (Some(json!([{"declaration": "c_op_new"}, 3])), "Unknown"),
        (
            Some(json!([{"declaration": "c_op_new", "member": null, "by": 1}])),
            "Unknown",
        ),
    ] {
        let mut report = projected(source, OPENS_CALLBACK);
        let field = report.unit_rows_mut()[0]["functions"][0]["contract_dependencies"]
            .as_object_mut()
            .expect("a dependency field");
        match &list {
            Some(list) => {
                field.insert("state_reads".to_owned(), list.clone());
            }
            None => {
                field.remove("state_reads").expect("the list is written");
            }
        }
        report.fold_callback_members(&environment());
        assert_eq!(function(&report, "handed")["status"], expected, "{list:?}");
    }
}

/// The published list of a row whose work, or a helper's, left no record is
/// absent (every state), and a state read by work no row answers for is on
/// every row that depends on its constructor.
#[test]
fn unattributed_work_is_never_read_as_no_read() {
    use qcore_c_gateway::contract_dependencies::Recording;
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, analyze_unrestricted_c11};
    if !super::tests::clang_available() {
        return;
    }
    let text = format!(
        "{PRELUDE}static void cycle(void) {{ struct op *o = c_op_new(2); c_op_destroy(o); }}\n\
         void helped(void) {{ cycle(); }}\n\
         void handed(void) {{ struct op *o = c_op_new(2); c_free(o); }}\n\
         void plain(void *p) {{ c_free(p); }}\n"
    );
    let contracts = environment();
    let recording = Recording::start();
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "helped",
        &contracts,
    );
    let record = recording.finish();
    let lists = |record: &qcore_c_gateway::contract_dependencies::UnitRecord| {
        let functions =
            ["cycle", "helped", "handed", "plain"].map(|name| json!({"function": name}));
        let mut row = json!({"functions": functions});
        crate::contract_dependencies::annotate_unit(&mut row, record, &result, &contracts)
            .expect("annotates");
        row["functions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["contract_dependencies"].get("state_reads").cloned())
            .collect::<Vec<_>>()
    };
    let callback = json!([read("c_op_new", Some("op.op_cb"))]);
    assert_eq!(
        lists(&record),
        [
            Some(callback.clone()),
            Some(callback),
            Some(json!([])),
            None
        ]
    );
    // A helper whose result came through another table than a summary's is
    // still followed.
    let mut unnamed = record.clone();
    unnamed.inferred.clear();
    assert_eq!(lists(&unnamed), lists(&record));
    let mut lost = record.clone();
    lost.functions.remove("cycle");
    assert_eq!(lists(&lost), [None, None, Some(json!([])), None]);
    let mut replayed = record.clone();
    replayed
        .unit_state_reads
        .insert(serde_json::from_value(typed("c_op_new", &[1])).unwrap());
    let lists = lists(&replayed);
    assert_eq!(lists[2], Some(json!([typed("c_op_new", &[1])])));
    assert_eq!(lists[3], None);
    // Work of a function that is no row is the unit's too.
    let mut elsewhere = record.clone();
    elsewhere
        .functions
        .insert("home".to_owned(), record.functions["cycle"].clone());
    let dependencies = qcore_c_gateway::contract_dependencies::row_dependencies(
        &elsewhere,
        match &result {
            Ok(qcore_c_gateway::legacy_c::UnrestrictedLegacyResult::Safe(certificate)) => {
                &certificate.summary
            }
            other => panic!("not Safe: {other:?}"),
        },
        &contracts,
    );
    assert_eq!(
        dependencies["handed"].state_reads.as_ref().unwrap().len(),
        1
    );
    assert!(
        dependencies["plain"]
            .state_reads
            .as_ref()
            .unwrap()
            .is_empty()
    );
}

/// A row that names no constructor stating a state keeps its bytes.
#[test]
fn a_row_naming_no_constructor_has_no_list() {
    if !super::tests::clang_available() {
        return;
    }
    let report = projected("void plain(void *p) { c_free(p); }", OPENS_NOTHING);
    let field = &function(&report, "plain")["contract_dependencies"];
    assert!(field.get("state_reads").is_none(), "{field}");
}

/// `QCore.ConstructedStateReads.vectorDemotes` against the fold.
#[test]
fn constructed_state_read_vectors_hold() {
    use qcore_c_gateway::constructed_state::StateStore;
    let file = crate::linker_parity::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/constructed_state_reads.vectors.json"
    ));
    let mut harness = file.harness();
    harness.assert_table(
        "fold",
        |row| {
            let one = |member: &str| json!([read("c_op_new", Some(member))]);
            let list = match row.str("record") {
                "missing" => None,
                "unreadable" => Some(json!([{"declaration": 1}])),
                "nothing" => Some(json!([])),
                "callback" => Some(one("op.op_cb")),
                "discriminant" => Some(one("op.type")),
                "both" => Some(json!([
                    read("c_op_new", Some("op.op_cb")),
                    read("c_op_new", Some("op.type")),
                ])),
                "every" => Some(json!([read("c_op_new", None)])),
                "unstated" => Some(one("op.payload")),
                other => panic!("unknown Record `{other}`"),
            };
            let declarations = if row.bool("named") {
                json!(["c_op_new"])
            } else {
                json!([])
            };
            let mut dependencies = json!({"declarations": declarations});
            if let Some(list) = list {
                dependencies["state_reads"] = list;
            }
            let mut units = vec![json!({
                "library": "l", "file": "a.c", "status": "Safe", "reason": null,
                "diagnostic_counts": {},
                "functions": [{"function": "f", "status": "Safe", "diagnostics": [],
                               "contract_dependencies": dependencies}],
            })];
            let mut state = StateFacts::default();
            for (kept, member) in [
                ("callback_kept", "op.op_cb"),
                ("discriminant_kept", "op.type"),
            ] {
                if !row.bool(kept) {
                    state.stores.insert(
                        member.to_owned(),
                        BTreeSet::from([StateStore::Other {
                            function: "g".to_owned(),
                            why: "a store".to_owned(),
                        }]),
                    );
                }
            }
            let facts = UnitFacts {
                library: "l".to_owned(),
                file: "a.c".to_owned(),
                facts: Some(MemberFacts::default()),
                state: Some(state),
                not_linked: false,
            };
            fold(&mut units, &[facts], &environment(), &mut BTreeMap::new());
            units[0]["functions"][0]["status"] == "Unknown"
        },
        |row| row.expected_bool(),
    );
    harness.assert_table(
        "values",
        |row| {
            use qcore_schemas::constructed_state::Rewrite;
            let mut state = StateFacts::default();
            let rewrite = |from: i64, to: i64, mask: Option<u64>| StateStore::Rewrite {
                function: "g".to_owned(),
                rewrite: Rewrite {
                    mask,
                    from: BTreeSet::from([from]),
                    to,
                },
            };
            let flag = |bits: u64| StateStore::FlagOr {
                function: "g".to_owned(),
                bits,
            };
            let stores = match row.str("stores") {
                "nothing" => vec![],
                "maskedFlag" => vec![flag(256)],
                "plainFlag" => vec![flag(4)],
                "inside" => vec![rewrite(1, 2, None)],
                "outside" => vec![rewrite(1, 4, None)],
                "elsewhere" => vec![rewrite(9, 4, None)],
                "twice" => vec![rewrite(1, 9, None), rewrite(9, 4, None)],
                "underMask" => vec![rewrite(1, 4, Some(256))],
                other => panic!("unknown Stores `{other}`"),
            };
            state
                .stores
                .insert("op.type".to_owned(), stores.into_iter().collect());
            let list = match row.str("values") {
                "asConstructed" => read("c_op_new", None),
                "unrecorded" => read("c_op_new", Some("op.type")),
                "one" => typed("c_op_new", &[1]),
                "two" => typed("c_op_new", &[1, 2]),
                "flagged" => typed("c_op_new", &[257]),
                other => panic!("unknown Values `{other}`"),
            };
            let needed = state_reads(
                &json!({"declarations": [], "state_reads": [list]}),
                &constructed_declarations(&environment()),
            );
            let run = stability(&[Some(&state)], "op.type", true, &|_: &str| false);
            needed
                .iter()
                .filter(|needed| needed.member == "op.type")
                .all(|needed| needed.stands(Some(&run)))
        },
        |row| row.expected_bool(),
    );
    harness.finish();
}

/// Card MEMBER-FOLD-UNLINKED-UNIT-NO-FACTS: an explicitly unlinked unit (not
/// compiled into the linked binary) does not open constructor-stated members,
/// while an analysed unit missing facts or an unpaired unit row still opens
/// every stated member fail-closed and demotes any row that read one.
#[test]
fn an_unlinked_unit_keeps_constructor_stated_members_while_missing_facts_open_them() {
    let reader_row = || {
        json!({
            "library": "l",
            "file": "a.c",
            "status": "Safe",
            "reason": null,
            "diagnostic_counts": {},
            "functions": [{
                "function": "f",
                "status": "Safe",
                "diagnostics": [],
                "contract_dependencies": {
                    "declarations": ["c_op_new"],
                    "state_reads": [{"declaration": "c_op_new", "member": "op.op_cb"}],
                },
            }],
        })
    };
    let analysed_facts = UnitFacts {
        library: "l".to_owned(),
        file: "a.c".to_owned(),
        facts: Some(MemberFacts::default()),
        state: Some(StateFacts::default()),
        not_linked: false,
    };
    let stub_row = json!({
        "library": "monkey-libevent",
        "file": "lib/monkey/tls/tls_stub.c",
        "status": "Unknown",
        "reason": "not linked: not compiled into fluent-bit",
        "diagnostic_counts": {},
        "functions": [],
    });
    let stub_facts = UnitFacts {
        library: "monkey-libevent".to_owned(),
        file: "lib/monkey/tls/tls_stub.c".to_owned(),
        facts: None,
        state: None,
        not_linked: true,
    };

    // 1. Unlinked unit beside an analysed unit: stated members stay kept and
    //    the reading row stays Safe.
    let mut units = vec![reader_row(), stub_row.clone()];
    let section = fold(
        &mut units,
        &[analysed_facts.clone(), stub_facts.clone()],
        &environment(),
        &mut BTreeMap::new(),
    );
    assert_eq!(units[0]["functions"][0]["status"], "Safe", "{section}");
    assert_eq!(
        section["constructed_states"]["members"]["op.op_cb"]["kept"], true,
        "{section}"
    );
    assert_eq!(
        section["constructed_states"]["members"]["op.type"]["kept"], true,
        "{section}"
    );
    assert_eq!(
        section["constructed_states"]["demoted"],
        json!([]),
        "{section}"
    );
    assert_eq!(section["units_without_facts"], 0, "{section}");
    assert_eq!(
        section["units_not_linked_named"],
        json!(["monkey-libevent/lib/monkey/tls/tls_stub.c"]),
        "{section}"
    );

    // 2. Analysed unit with missing state facts (`not_linked: false`): every
    //    stated member opens fail-closed and the reading row is demoted.
    let missing_row = json!({
        "library": "l",
        "file": "missing.c",
        "status": "Unknown",
        "reason": "preprocessing failed",
        "diagnostic_counts": {},
        "functions": [],
    });
    let missing_facts = UnitFacts {
        library: "l".to_owned(),
        file: "missing.c".to_owned(),
        facts: None,
        state: None,
        not_linked: false,
    };
    let mut units = vec![reader_row(), stub_row.clone(), missing_row.clone()];
    let section = fold(
        &mut units,
        &[analysed_facts.clone(), stub_facts.clone(), missing_facts],
        &environment(),
        &mut BTreeMap::new(),
    );
    assert_eq!(units[0]["functions"][0]["status"], "Unknown", "{section}");
    assert_eq!(
        section["constructed_states"]["members"]["op.op_cb"]["kept"], false,
        "{section}"
    );
    assert_eq!(
        section["constructed_states"]["members"]["op.type"]["kept"], false,
        "{section}"
    );
    assert_eq!(
        section["constructed_states"]["demoted"]
            .as_array()
            .map(Vec::len),
        Some(1),
        "{section}"
    );
    assert_eq!(section["units_without_facts"], 1, "{section}");
    assert_eq!(
        section["units_without_facts_named"],
        json!(["l/missing.c"]),
        "{section}"
    );

    // 3. Unpaired unit row (no `UnitFacts` entry, e.g. absent from compile
    //    database): still opens every stated member fail-closed.
    let mut units = vec![reader_row(), stub_row, missing_row];
    let section = fold(
        &mut units,
        &[analysed_facts, stub_facts],
        &environment(),
        &mut BTreeMap::new(),
    );
    assert_eq!(units[0]["functions"][0]["status"], "Unknown", "{section}");
    assert_eq!(
        section["constructed_states"]["members"]["op.op_cb"]["kept"], false,
        "{section}"
    );
    assert_eq!(section["units_without_facts"], 1, "{section}");
}
