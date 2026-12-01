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

//! Card FB-LEDGER-LOG-ARGUMENT-ORDER (gateway rule 92, route T). The real
//! Fluent Bit `046accf6` log sites pass a name getter's call
//! (`flb_output_name(..)` / `flb_input_name(..)`) beside unsequenced field
//! reads in `flb_log_print`'s arguments, and route T refuses that argument
//! list before rule 92 reads anything.
//!
//! The first test is the probe: route T's refusal at base on every real
//! site, pinned before any semantic change. The sites are
//! `src/flb_input_chunk.c:66-92` (both helpers whole), `sb.c:262-290`
//! (`sb_append_chunk_to_segregated_backlog` whole), `sb.c:228-238` (the
//! exact statement inside its list loop, which route T does not read), and
//! `flb_input_chunk_set_limits` / `flb_input_chunk_protect` whole and
//! verbatim from the FB-MBL-PINNED-BODIES fixture
//! (`tests/fixtures/fb_046accf6/mem_buf_limit_bodies.c`, the pinned build's
//! preprocessed text, SHA-256 `75c9e2c2…`).

use super::*;

/// Route T's refusal of an opaque call beside unsequenced operands.
const UNSEQUENCED: &str = "unsequenced call/read operands require an explicit ordering model";

const BODIES: &str = include_str!("../fixtures/fb_046accf6/mem_buf_limit_bodies.c");

// What the pinned bodies name: FB-MBL-PINNED-BODIES' prelude, one copy
// (card MEMORY-MODEL-COMPAT-LAYER), its model-dependent typedefs from the
// shared memory-model fragment.
use super::mem_buf_limit::pinned::PRELUDE;

/// The callees `set_limits` and `protect` name.
const PINNED_CALLS: &[&str] = &[
    "flb_input_chunk_total_size",
    "flb_input_chunk_is_mem_overlimit",
    "flb_input_chunk_is_storage_overlimit",
    "flb_input_rate_gate_maybe_resume",
    "flb_input_rate_gate_protect",
    "flb_input_resume",
    "flb_input_pause",
    "flb_log_check",
    "flb_log_print",
    "flb_input_name",
];

const PINNED_RECORDS: &[&str] = &[
    "flb_input_instance",
    "flb_storage_input",
    "flb_config",
    "flb_input_chunk",
    "cio_ctx",
    "flb_input_plugin",
];

fn pinned_signature(function: &str) -> (&'static str, &'static [&'static str]) {
    match function {
        "flb_input_chunk_set_limits" => (FB_SIZE_T, &["struct flb_input_instance *"]),
        "flb_input_chunk_protect" => ("int", &["struct flb_input_instance *", FB_SIZE_T]),
        other => panic!("no pinned body {other}"),
    }
}

/// Route T at base over a pinned body, under rule 92's node admission.
fn import_pinned_at_base(function: &str) -> Result<SourceSummary, String> {
    let (result, types) = pinned_signature(function);
    let source = format!("{PRELUDE}{BODIES}");
    let results = import_source_functions_admitting(
        &under_fb_046accf6_target(C11TranslationUnit {
            source: &source,
            ..Default::default()
        }),
        "046accf6",
        &[function],
        &SourceImportProfile {
            records: PINNED_RECORDS,
            sizeof_types: T_SIZEOF,
            signature_constraints: &[(function, result, types)],
            restricted_calls: PINNED_CALLS,
        },
        &LEDGER_ADMISSION,
    )
    .expect("unit admitted");
    match results.into_iter().next() {
        Some(SourceResult::Summary(summary)) => Ok(summary),
        Some(SourceResult::Unknown { reason, .. }) => Err(reason),
        None => panic!("no result"),
    }
}

#[test]
fn probe_route_t_refuses_every_real_log_site_at_base() {
    if !clang_available() {
        return;
    }
    let output = ["struct flb_output_instance *", SIZE_T];
    // `src/flb_input_chunk.c:66-92`, both helpers whole (`:70-72`, `:83-85`).
    for function in [
        "flb_input_chunk_output_size_subtract",
        "input_chunk_output_size_add",
    ] {
        assert_eq!(
            import(HELPERS, function, "void", &output, &["flb_output_instance"]).err(),
            Some(UNSEQUENCED.into()),
            "{function}"
        );
    }
    // `sb.c:262-290` whole (the log at `:278-282`), and the statement at
    // `sb.c:228-238` (the log at `:229-233`) as its loop iteration.
    assert_eq!(
        import(
            &append("", SB_CHARGE, ""),
            "sb_append",
            "int",
            APPEND_TYPES,
            SB_RECORDS
        )
        .err(),
        Some(UNSEQUENCED.into())
    );
    assert_eq!(
        import(
            &remove(SB_DISCHARGE),
            "sb_remove_match",
            "void",
            REMOVE_TYPES,
            SB_RECORDS
        )
        .err(),
        Some(UNSEQUENCED.into())
    );
    // The two pinned mem_buf_limit bodies, whole and verbatim.
    for function in ["flb_input_chunk_set_limits", "flb_input_chunk_protect"] {
        assert_eq!(
            import_pinned_at_base(function).err(),
            Some(UNSEQUENCED.into()),
            "{function}"
        );
    }
}

// ---------------------------------------------------------------------------
// The ordering reading: rule 92 over the real argument lists.
// ---------------------------------------------------------------------------

use super::mem_buf_limit::{
    Event, PROTECT_VECTORS, RESUME_VECTORS, paths, protect_rows, resume_rows, resumes,
};
use crate::typed_source::SourceOperation as Op;
use crate::typed_source::budget::{MAX_CONSUMER_PATHS, PathBudget};
use crate::typed_source::ordering::{OperandKind, base_admits, ordered_admits, prove_read_only};

/// `src/flb_output.c:1321-1328` at `046accf6`, in its own unit, over the
/// record cut to the two fields it reads.
const OUTPUT_NAME: &str = "\
struct flb_output_instance { char *alias; char *name; };
const char *flb_output_name(struct flb_output_instance *ins)
{
    if (ins->alias) {
        return ins->alias;
    }

    return ins->name;
}
";

/// `src/flb_input.c:1143-1150` at `046accf6`, likewise.
const INPUT_NAME: &str = "\
struct flb_input_instance { char *alias; char *name; };
const char *flb_input_name(struct flb_input_instance *ins)
{
    if (ins->alias) {
        return ins->alias;
    }

    return ins->name;
}
";

fn unit(source: &str) -> C11TranslationUnit<'_> {
    C11TranslationUnit {
        source,
        ..Default::default()
    }
}

/// A unit of the pinned bodies, or of a getter beside them, under the pinned
/// text's recorded target (card MEMORY-MODEL-COMPAT-LAYER).
fn pinned_unit(source: &str) -> C11TranslationUnit<'_> {
    under_fb_046accf6_target(unit(source))
}

fn first(results: Vec<SourceResult>) -> Result<SourceSummary, String> {
    match results.into_iter().next() {
        Some(SourceResult::Summary(summary)) => Ok(summary),
        Some(SourceResult::Unknown { reason, .. }) => Err(reason),
        None => panic!("no result"),
    }
}

/// As the parent's `import`, through rule 92's ordered import with the
/// getter bodies in `bodies`.
fn import_ordered(
    source: &str,
    function: &str,
    result: &str,
    types: &[&str],
    records: &[&str],
    bodies: &[&str],
) -> Result<SourceSummary, String> {
    let calls: &[&str] = &[
        "flb_log_check",
        "flb_log_print",
        "flb_output_name",
        "flb_errno_print",
        "sb_allocate_chunk",
        "sb_destroy_chunk",
        "mk_list_add",
        "mk_list_del",
        "hook_fails",
        "pick",
        "other",
    ];
    let body_units = bodies.iter().map(|body| unit(body)).collect::<Vec<_>>();
    let body_refs = body_units.iter().collect::<Vec<_>>();
    first(
        import_ledger_functions(
            &unit(source),
            "046accf6",
            &[function],
            &SourceImportProfile {
                records,
                sizeof_types: T_SIZEOF,
                signature_constraints: &[(function, result, types)],
                restricted_calls: calls,
            },
            &body_refs,
        )
        .expect("unit admitted"),
    )
}

fn helper_whole(source: &str, function: &str, bodies: &[&str]) -> Result<SourceSummary, String> {
    import_ordered(
        source,
        function,
        "void",
        &["struct flb_output_instance *", SIZE_T],
        &["flb_output_instance"],
        bodies,
    )
}

/// The functions each path calls, in order.
fn called(summary: &SourceSummary) -> Vec<Vec<String>> {
    summary
        .paths()
        .iter()
        .map(|path| {
            path.operations
                .iter()
                .filter_map(|operation| match operation {
                    Op::Call { function, .. } => Some(function.clone()),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

#[test]
fn rule_92_reads_the_fs_chunks_size_helpers_whole() {
    if !clang_available() {
        return;
    }
    let fs = spec("fs_chunks_size", None);
    for (function, expected) in [
        (
            "flb_input_chunk_output_size_subtract",
            vec![UnderflowClamp, UnderflowClamp, Discharge],
        ),
        (
            "input_chunk_output_size_add",
            vec![OverflowClamp, OverflowClamp, Charge],
        ),
    ] {
        let summary = helper_whole(HELPERS, function, &[OUTPUT_NAME])
            .unwrap_or_else(|reason| panic!("{function}: {reason}"));
        assert_eq!(transitions(&summary, &fs), Ok(expected), "{function}");
        // Nothing is elided: the logging arm calls the check, the getter and
        // the print, in source order, as opaque calls.
        assert_eq!(
            called(&summary),
            vec![
                vec!["flb_log_check", "flb_output_name", "flb_log_print"],
                vec!["flb_log_check"],
                vec![],
            ],
            "{function}"
        );
        // The same function through the base entry keeps the base refusal.
        assert_eq!(
            import(
                HELPERS,
                function,
                "void",
                &["struct flb_output_instance *", SIZE_T],
                &["flb_output_instance"]
            )
            .err(),
            Some(UNSEQUENCED.into())
        );
    }
}

#[test]
fn rule_92_reads_the_storage_backlog_sites_whole() {
    if !clang_available() {
        return;
    }
    let append_whole = import_ordered(
        &append("", SB_CHARGE, ""),
        "sb_append",
        "int",
        APPEND_TYPES,
        SB_RECORDS,
        &[OUTPUT_NAME],
    )
    .unwrap();
    assert_eq!(
        transitions(&append_whole, &backlog_spec()),
        Ok(vec![OverflowClamp, OverflowClamp, Charge])
    );
    let remove_whole = import_ordered(
        &remove(SB_DISCHARGE),
        "sb_remove_match",
        "void",
        REMOVE_TYPES,
        SB_RECORDS,
        &[OUTPUT_NAME],
    )
    .unwrap();
    assert_eq!(
        transitions(&remove_whole, &backlog_spec()),
        Ok(vec![
            UnderflowClamp,
            UnderflowClamp,
            UnderflowClamp,
            UnderflowClamp,
            Discharge,
            Discharge
        ])
    );
    // The mutation control still refuses with the real argument lists.
    let doubled = format!("{SB_DISCHARGE}\n        {SB_DISCHARGE}");
    let doubled = import_ordered(
        &remove(&doubled),
        "sb_remove_match",
        "void",
        REMOVE_TYPES,
        SB_RECORDS,
        &[OUTPUT_NAME],
    )
    .unwrap();
    assert_eq!(
        transitions(&doubled, &backlog_spec()),
        Err(NOT_PAIRED.into())
    );
}

/// A pinned body through rule 92's ordered import, with `flb_input_name`'s
/// body (if given) in its own unit.
fn import_pinned_ordered(function: &str, bodies: &[&str]) -> Result<SourceSummary, String> {
    let (result, types) = pinned_signature(function);
    let source = format!("{PRELUDE}{BODIES}");
    let body_units = bodies
        .iter()
        .map(|body| pinned_unit(body))
        .collect::<Vec<_>>();
    let body_refs = body_units.iter().collect::<Vec<_>>();
    first(
        import_ledger_functions(
            &pinned_unit(&source),
            "046accf6",
            &[function],
            &SourceImportProfile {
                records: PINNED_RECORDS,
                sizeof_types: T_SIZEOF,
                signature_constraints: &[(function, result, types)],
                restricted_calls: PINNED_CALLS,
            },
            &body_refs,
        )
        .expect("unit admitted"),
    )
}

#[test]
fn protect_reads_whole_and_matches_protect_vectors_row_for_row() {
    if !clang_available() {
        return;
    }
    let protect = import_pinned_ordered("flb_input_chunk_protect", &[INPUT_NAME]).unwrap();
    // FB-MBL-PINNED-BODIES' 8 paths: `protect_vectors`' 6, two of them split
    // again by their log call's `flb_log_check` arm.
    assert_eq!(protect.paths().len(), 8);
    let mut rows = protect_rows(&protect);
    rows.dedup();
    assert_eq!(rows, PROTECT_VECTORS);
    // Each logging arm keeps its getter and print as opaque calls, before
    // the pause and its status write.
    let all = paths(&protect);
    let logged = all
        .iter()
        .filter(|events| {
            events
                .iter()
                .any(|event| matches!(event, Event::Call(name, _) if name == "flb_log_print"))
        })
        .count();
    assert_eq!(logged, 2);
    for events in &all {
        let position = |wanted: &str| {
            events
                .iter()
                .position(|event| matches!(event, Event::Call(name, _) if name == wanted))
        };
        if let Some(print) = position("flb_log_print") {
            assert!(position("flb_input_name").is_some_and(|getter| getter < print));
            assert!(position("flb_input_pause").is_some_and(|pause| print < pause));
        }
    }
}

#[test]
fn set_limits_gets_past_the_log_arguments_to_the_path_bound() {
    if !clang_available() {
        return;
    }
    // Under route T's default budget the bound still refuses (525 paths
    // against 64): FB-MBL-PINNED-BODIES reads it whole only through a
    // budgeted import (below).
    assert_eq!(
        import_pinned_ordered("flb_input_chunk_set_limits", &[INPUT_NAME]).err(),
        Some("callback path limit exceeded".into())
    );
    // Without the getter's body it stops at the arguments, as at base.
    assert_eq!(
        import_pinned_ordered("flb_input_chunk_set_limits", &[]).err(),
        Some(UNSEQUENCED.into())
    );
}

/// Card FB-MBL-PINNED-BODIES (rule 11l(7)): `set_limits` whole through rule
/// 92's ordered import under a path budget, from `source` (the pinned
/// bodies, or a mutant of them).
fn import_set_limits_budgeted(source: &str, paths: usize) -> Result<SourceSummary, String> {
    let function = "flb_input_chunk_set_limits";
    let (result, types) = pinned_signature(function);
    let source = format!("{PRELUDE}{source}");
    let input_name = pinned_unit(INPUT_NAME);
    first(
        import_ledger_functions_budgeted(
            &pinned_unit(&source),
            "046accf6",
            &[function],
            &SourceImportProfile {
                records: PINNED_RECORDS,
                sizeof_types: T_SIZEOF,
                signature_constraints: &[(function, result, types)],
                restricted_calls: PINNED_CALLS,
            },
            &[&input_name],
            PathBudget::new(paths).unwrap(),
        )
        .expect("unit admitted"),
    )
}

#[test]
fn set_limits_reads_whole_under_a_budget_and_matches_resume_vectors_row_for_row() {
    if !clang_available() {
        return;
    }
    // Exact: 525 paths (`QCore.TypedSourcePathBudget.set_limits_paths`). One
    // fewer refuses, as the default 64 does; the frontier never shrinks, so
    // the budget decides only whether the list is returned (`run_complete`).
    assert_eq!(
        import_set_limits_budgeted(BODIES, 524).err(),
        Some("callback path limit exceeded".into())
    );
    let whole = import_set_limits_budgeted(BODIES, 525).unwrap();
    assert_eq!(whole.paths().len(), 525);
    // A larger budget returns the same summary (`run_mono`).
    assert_eq!(
        import_set_limits_budgeted(BODIES, MAX_CONSUMER_PATHS).unwrap(),
        whole
    );
    // r88's resume rows, read from the memory half of every whole path,
    // are `resume_vectors` row for row; the storage half, the rate gate and
    // the collector resume write neither the snapshot nor `mem_buf_status`.
    let rows = resume_rows(&whole).unwrap();
    let mut expected = RESUME_VECTORS.to_vec();
    expected.sort();
    assert_eq!(rows, expected);
    for (over, running, active, paused, resumed) in rows {
        assert_eq!(resumed, resumes(over, running, active, paused));
    }
    // The collector resume and its two log arms stay opaque calls on the
    // path, each print after its getter and after `flb_input_resume`.
    let all = paths(&whole);
    let position = |events: &[Event], wanted: &str| {
        events
            .iter()
            .position(|event| matches!(event, Event::Call(name, _) if name == wanted))
    };
    let resumed = all
        .iter()
        .filter(|events| position(events, "flb_input_resume").is_some())
        .count();
    assert_eq!(resumed, 5 * 5 * 2 * 4);
    for events in &all {
        if let Some(print) = position(events, "flb_log_print") {
            assert!(position(events, "flb_input_name").is_some_and(|getter| getter < print));
            assert!(position(events, "flb_input_resume").is_some_and(|resume| resume < print));
        }
    }
}

#[test]
fn a_mutated_whole_set_limits_reads_other_rows() {
    if !clang_available() {
        return;
    }
    let expected = {
        let mut rows = RESUME_VECTORS.to_vec();
        rows.sort();
        rows
    };
    // A resume without the limit test: the `(over, .., no resume)` row is
    // gone.
    let unguarded = mutant(
        BODIES,
        "    if (flb_input_chunk_is_mem_overlimit(in) == 0 &&\n        in->config->is_running == 1 &&",
        "    if (in->config->is_running == 1 &&",
    );
    let rows =
        resume_rows(&import_set_limits_budgeted(&unguarded, MAX_CONSUMER_PATHS).unwrap()).unwrap();
    assert!(!rows.contains(&(true, true, true, true, false)));
    assert_ne!(rows, expected);
    // A snapshot written from another value.
    let stale = mutant(
        BODIES,
        "    in->mem_chunks_size = total;\n    mem_limit_cleared",
        "    in->mem_chunks_size = 0;\n    mem_limit_cleared",
    );
    assert!(resume_rows(&import_set_limits_budgeted(&stale, MAX_CONSUMER_PATHS).unwrap()).is_err());
    // `mem_buf_status` written again in the collector resume, past the
    // memory half the model reads.
    let late = mutant(
        BODIES,
        "        flb_input_resume(in);\n",
        "        flb_input_resume(in);\n        in->mem_buf_status = 1;\n",
    );
    assert_eq!(
        resume_rows(&import_set_limits_budgeted(&late, MAX_CONSUMER_PATHS).unwrap()).err(),
        Some("written after the memory half".into())
    );
}

/// `flb_output_name`'s definition in `source`.
fn definition(source: &str) -> serde_json::Value {
    let unit = unit(source);
    let text = crate::legacy_c::validate_unrestricted_c11(&unit).unwrap();
    crate::typed_c_ast::function_ast(&text, &unit, "flb_output_name").unwrap()
}

/// The getter with `old` replaced by `new`.
fn mutant(source: &str, old: &str, new: &str) -> String {
    let changed = source.replace(old, new);
    assert_ne!(changed, source, "{old}");
    changed
}

#[test]
fn a_getter_not_proved_read_only_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    let subtract = "flb_input_chunk_output_size_subtract";
    let wider = mutant(
        OUTPUT_NAME,
        "struct flb_output_instance { char *alias; char *name; };\n",
        "struct flb_output_instance { char *alias; char *name; int hits; };\n\
         const char *flb_output_alias(struct flb_output_instance *ins);\n",
    );
    let name = "    return ins->name;";
    for (body, reason) in [
        (
            mutant(
                OUTPUT_NAME,
                name,
                "    ins->alias = 0;\n    return ins->name;",
            ),
            "getter body holds statement `BinaryOperator` `=`",
        ),
        (
            mutant(&wider, name, "    ins->hits++;\n    return ins->name;"),
            "getter body holds statement `UnaryOperator` `++`",
        ),
        (
            mutant(&wider, name, "    ins->hits += 1;\n    return ins->name;"),
            "getter body holds statement `CompoundAssignOperator` `+=`",
        ),
        (
            mutant(&wider, name, "    return flb_output_alias(ins);"),
            "getter body holds expression `CallExpr`",
        ),
        (
            mutant(
                OUTPUT_NAME,
                name,
                "    const char *n = ins->name;\n    return n;",
            ),
            "getter body holds statement `DeclStmt`",
        ),
        (
            mutant(OUTPUT_NAME, "char *name; };", "char * volatile name; };"),
            "getter reads a volatile object",
        ),
    ] {
        assert_eq!(
            prove_read_only(&definition(&body)).err().as_deref(),
            Some(reason),
            "{body}"
        );
        assert_eq!(
            helper_whole(HELPERS, subtract, &[&body]).err(),
            Some(UNSEQUENCED.into()),
            "{body}"
        );
    }
    // The pinned getter is proved, with the signature Clang spells.
    assert_eq!(
        prove_read_only(&definition(OUTPUT_NAME)).as_deref(),
        Ok("const char *(struct flb_output_instance *)")
    );
    // No body anywhere (an uncontracted getter): refused.
    assert_eq!(
        helper_whole(HELPERS, subtract, &[]).err(),
        Some(UNSEQUENCED.into())
    );
    // Two definitions (the caller's unit and a body unit): refused; the
    // caller's own definition alone is proved.
    let defined_here = format!(
        "{HELPERS}const char *flb_output_name(struct flb_output_instance *in) {{ return 0; }}\n"
    );
    assert!(helper_whole(&defined_here, subtract, &[]).is_ok());
    assert_eq!(
        helper_whole(&defined_here, subtract, &[OUTPUT_NAME]).err(),
        Some(UNSEQUENCED.into())
    );
    // A body whose signature is not the one the caller calls: refused.
    let other_signature = mutant(
        OUTPUT_NAME,
        "const char *flb_output_name(",
        "char *flb_output_name(",
    );
    assert_eq!(
        helper_whole(HELPERS, subtract, &[&other_signature]).err(),
        Some(UNSEQUENCED.into())
    );
}

#[test]
fn an_unproved_operand_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    let subtract = "flb_input_chunk_output_size_subtract";
    let declared = mutant(
        HELPERS,
        "const char *flb_output_name(struct flb_output_instance *in);\n",
        "const char *flb_output_name(struct flb_output_instance *in);\n\
         struct flb_output_instance *pick(struct flb_output_instance *in);\n\
         size_t other(struct flb_output_instance *in);\n",
    );
    // Another call beside the getter and the reads: no body proves it.
    let beside = declared.replacen(
        "flb_output_name(o_ins), o_ins->fs_chunks_size, bytes",
        "flb_output_name(o_ins), other(o_ins), bytes",
        1,
    );
    assert_ne!(beside, declared);
    assert_eq!(
        helper_whole(&beside, subtract, &[OUTPUT_NAME]).err(),
        Some(UNSEQUENCED.into())
    );
    // A getter whose own argument is a call.
    let nested = declared.replacen("flb_output_name(o_ins)", "flb_output_name(pick(o_ins))", 1);
    assert_ne!(nested, declared);
    assert_eq!(
        helper_whole(&nested, subtract, &[OUTPUT_NAME]).err(),
        Some(UNSEQUENCED.into())
    );
    // An operator's operands are not a call's argument list: a getter call
    // beside a read under `+` keeps the base refusal.
    let operator = declared.replacen(
        "o_ins->fs_chunks_size, bytes);\n        o_ins->fs_chunks_size = 0;",
        "o_ins->fs_chunks_size + (flb_output_name(o_ins) == 0), bytes);\n        o_ins->fs_chunks_size = 0;",
        1,
    );
    assert_ne!(operator, declared);
    assert_eq!(
        helper_whole(&operator, subtract, &[OUTPUT_NAME]).err(),
        Some(UNSEQUENCED.into())
    );
}

/// The kind vectors `QCore.LogArgumentOrder.kind_vectors` restates.
#[test]
fn operand_kind_vectors() {
    use OperandKind::*;
    let kinds = [Inert, Read, Getter, Opaque];
    let mut rows = Vec::new();
    for a in kinds {
        for b in kinds {
            rows.push((a, b, base_admits(&[a, b]), ordered_admits(&[a, b])));
        }
    }
    let select = |base: bool, ordered: bool| {
        rows.iter()
            .filter(|row| row.2 == base && row.3 == ordered)
            .map(|row| (row.0, row.1))
            .collect::<Vec<_>>()
    };
    // Newly admitted: read-only operands beside each other.
    assert_eq!(
        select(false, true),
        vec![(Read, Getter), (Getter, Read), (Getter, Getter)]
    );
    // Still refused: an unproved call beside another effectful operand.
    assert_eq!(
        select(false, false),
        vec![
            (Read, Opaque),
            (Getter, Opaque),
            (Opaque, Read),
            (Opaque, Getter),
            (Opaque, Opaque)
        ]
    );
    // The ordering reading never refuses what the base admits.
    assert!(rows.iter().all(|row| !row.2 || row.3));
    // The pinned argument lists: (level, file, line, format, name, two
    // reads) and protect's storage log (.., name, two reads through `cio`).
    let log = [Inert, Inert, Inert, Inert, Getter, Read, Read];
    assert!(!base_admits(&log) && ordered_admits(&log));
    let log = [Inert, Inert, Inert, Inert, Getter, Read, Opaque];
    assert!(!ordered_admits(&log));
}
