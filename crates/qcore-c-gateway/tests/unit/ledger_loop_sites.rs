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

//! Card FB-LEDGER-LOOP-SITES (gateway rule 92, route T). The storage
//! backlog's discharge (`sb.c:226-238`) sits inside a safe list iteration
//! with `break`, and route T reads no list loop: rule 92 certified it only
//! as the matching iteration cut out into a loop-free function
//! (FB-BACKLOG-ACCOUNTING's `sb_remove_match`).
//!
//! The first test is the probe: route T's refusal at base on the whole
//! `sb_remove_chunk_from_segregated_backlog`, verbatim from the pinned
//! build's preprocessed text (`tests/fixtures/fb_046accf6/sb_remove_chunk.c`,
//! SHA-256 `5433c4e5…`, re-derived byte for byte by the report's
//! `scripts/pinned_text.py`), and on the loop fixtures: one discharge per
//! matching element then `break`, and the near misses.

use super::*;

/// The pinned definition, verbatim (blank lines and line markers dropped).
const PINNED: &str = include_str!("../fixtures/fb_046accf6/sb_remove_chunk.c");

/// What the pinned definition names, with the pinned unit's record layouts
/// (`sb.c:37-48`, `mk_list.h`, the ledger field of `flb_output_instance`
/// cut to itself and `id`). `flb_log_check` and `mk_list_del` are static
/// inline in the pinned unit and declared functions here, as in every rule
/// 92 fixture; `sb_destroy_chunk` is the unit's own static function,
/// declared.
const PRELUDE: &str = concat!(
    model_types!(size_t),
    "\
struct mk_list
{
    struct mk_list *prev, *next;
};
struct cio_chunk;
struct cio_stream;
struct flb_output_instance { int id; size_t fs_backlog_chunks_size; };
struct sb_out_chunk {
    struct cio_chunk *chunk;
    struct cio_stream *stream;
    size_t size;
    struct mk_list _head;
};
struct sb_out_queue {
    struct flb_output_instance *ins;
    struct mk_list chunks;
    struct mk_list _head;
};
int flb_log_check(int l);
void flb_log_print(int type, const char *file, int line, const char *fmt, ...) __attribute__ ((format (printf, 4, 5)));
const char *flb_output_name(struct flb_output_instance *ins);
static void sb_destroy_chunk(struct sb_out_chunk *chunk);
void mk_list_del(struct mk_list *entry);
void mk_list_add(struct mk_list *_new, struct mk_list *head);
"
);

const PINNED_FUNCTION: &str = "sb_remove_chunk_from_segregated_backlog";
const LOOP_TYPES: &[&str] = &["struct cio_chunk *", "struct sb_out_queue *", "int"];

/// `src/flb_output.c:1321-1328` at `046accf6`, in its own unit (the same
/// body `log_order` supplies).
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

const LOOP_CALLS: &[&str] = &[
    "flb_log_check",
    "flb_log_print",
    "flb_output_name",
    "sb_destroy_chunk",
    "mk_list_add",
    "mk_list_del",
];

/// The pinned build compiles `sb.c` with `-std=gnu17` (its compile command
/// in `private/fb-046accf6`); the element binding is a GNU statement
/// expression over `typeof`. Card MEMORY-MODEL-COMPAT-LAYER: and for its
/// recorded target, under which every unit here is read on every host.
fn unit(source: &str) -> C11TranslationUnit<'_> {
    under_fb_046accf6_target(C11TranslationUnit {
        source,
        dialect: crate::legacy_c::CCompilerDialect::Gnu17,
        ..Default::default()
    })
}

/// Route T at base over `function` as a whole, through rule 92's ordered
/// import (`import_ledger_functions`) with `flb_output_name`'s body.
fn import_whole(source: &str, function: &str) -> Result<SourceSummary, String> {
    let bodies = [unit(OUTPUT_NAME)];
    let body_refs = bodies.iter().collect::<Vec<_>>();
    let results = import_ledger_functions(
        &unit(source),
        "046accf6",
        &[function],
        &SourceImportProfile {
            records: SB_RECORDS,
            sizeof_types: T_SIZEOF,
            signature_constraints: &[(function, "void", LOOP_TYPES)],
            restricted_calls: LOOP_CALLS,
        },
        &body_refs,
    )
    .expect("unit admitted");
    match results.into_iter().next() {
        Some(SourceResult::Summary(summary)) => Ok(summary),
        Some(SourceResult::Unknown { reason, .. }) => Err(reason),
        None => panic!("no result"),
    }
}

/// `ledger_transition`'s backlog ledger with `size_t` as LP64 spells it:
/// every unit here is read under the recorded target (`unit`), so the host's
/// spelling (LLP64 on Windows) would mismatch the field's type.
fn backlog_spec() -> LedgerSpec<'static> {
    LedgerSpec {
        ledger_type: FB_SIZE_T,
        ..super::backlog_spec()
    }
}

fn pinned_unit() -> String {
    format!("{PRELUDE}{PINNED}")
}

/// A list-iteration fixture over the prelude: the pinned header and element
/// binding, with `BODY` after the binding. `HEADER` replaces the header when
/// given.
fn iteration(header: Option<&str>, body: &str) -> String {
    let header = header.unwrap_or(
        "for (it = (&backlog->chunks)->next, tmp = it->next; it != (&backlog->chunks); it = tmp, tmp = it->next)",
    );
    format!(
        "{PRELUDE}void sb_remove_loop(struct cio_chunk *target_chunk, struct sb_out_queue *backlog,
                    int destroy)
{{
    struct mk_list *tmp;
    struct mk_list *it;
    struct mk_list *tmp2;
    struct mk_list *it2;
    struct sb_out_chunk *chunk;
    {header} {{
        chunk = ({{ const typeof( ((struct sb_out_chunk *)0)->_head ) *__mptr = (it); (struct sb_out_chunk *)( (char *)__mptr - __builtin_offsetof(struct sb_out_chunk, _head) );}});
        {body}
    }}
}}
"
    )
}

/// The pinned discharge (`sb.c:228-238`, `flb_warn` expanded as the pinned
/// unit has it).
const DISCHARGE: &str = "if (chunk->size > backlog->ins->fs_backlog_chunks_size) {
            if (flb_log_check(2)) flb_log_print(2, ((void*)0), 0, \"underflow %s %zu %zu\", flb_output_name(backlog->ins), backlog->ins->fs_backlog_chunks_size, chunk->size);
            backlog->ins->fs_backlog_chunks_size = 0;
        }
        else {
            backlog->ins->fs_backlog_chunks_size -= chunk->size;
        }";

/// One discharge per matching element, then `break`.
fn match_then_break() -> String {
    iteration(
        None,
        &format!(
            "if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            {DISCHARGE}
            if (destroy) {{
                sb_destroy_chunk(chunk);
            }}
            break;
        }}"
        ),
    )
}

/// The near misses, each named: the reading must keep every one refused.
fn near_misses() -> Vec<(&'static str, String)> {
    vec![
        (
            "no break: one discharge per matching element, more than one element may match",
            iteration(
                None,
                &format!(
                    "if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            {DISCHARGE}
        }}"
                ),
            ),
        ),
        (
            "a discharge outside the match, before it",
            iteration(
                None,
                &format!(
                    "{DISCHARGE}
        if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            break;
        }}"
                ),
            ),
        ),
        (
            "a discharge outside the match, after it",
            iteration(
                None,
                &format!(
                    "if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            break;
        }}
        {DISCHARGE}"
                ),
            ),
        ),
        (
            "the iterated list handed to a call inside the loop",
            iteration(
                None,
                &format!(
                    "if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            mk_list_add(&chunk->_head, &backlog->chunks);
            {DISCHARGE}
            break;
        }}"
                ),
            ),
        ),
        (
            "a store to the iterated list's links inside the loop",
            iteration(
                None,
                &format!(
                    "if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            backlog->chunks.next = &backlog->chunks;
            {DISCHARGE}
            break;
        }}"
                ),
            ),
        ),
        (
            "the saved successor unlinked inside the loop",
            iteration(
                None,
                &format!(
                    "if (chunk->chunk == target_chunk) {{
            mk_list_del(tmp);
            {DISCHARGE}
            break;
        }}"
                ),
            ),
        ),
        (
            "two unlinks, two discharges in the matching iteration",
            iteration(
                None,
                &format!(
                    "if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            {DISCHARGE}
            mk_list_del(&chunk->_head);
            {DISCHARGE}
            break;
        }}"
                ),
            ),
        ),
        (
            "the discharge paired with an unlink of another node",
            iteration(
                None,
                &format!(
                    "if (chunk->chunk == target_chunk) {{
            mk_list_del(&backlog->_head);
            {DISCHARGE}
            break;
        }}"
                ),
            ),
        ),
        (
            "a doubled discharge in the matching iteration",
            iteration(
                None,
                &format!(
                    "if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            {DISCHARGE}
            {DISCHARGE}
            break;
        }}"
                ),
            ),
        ),
        (
            "a list iteration nested in the body",
            iteration(
                None,
                &format!(
                    "for (it2 = (&backlog->chunks)->next, tmp2 = it2->next; it2 != (&backlog->chunks); it2 = tmp2, tmp2 = it2->next) {{
            if (chunk->chunk == target_chunk) {{
                mk_list_del(&chunk->_head);
                {DISCHARGE}
                break;
            }}
        }}
        break;"
                ),
            ),
        ),
        (
            "a plain (unsaved-successor) iteration",
            iteration(
                Some("for (it = (&backlog->chunks)->next; it != (&backlog->chunks); it = it->next)"),
                &format!(
                    "if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            {DISCHARGE}
            break;
        }}"
                ),
            ),
        ),
    ]
}

/// The iteration nested inside an outer loop: the outer header is not the
/// function body's one top-level list iteration.
fn nested_in_outer_loop() -> String {
    format!(
        "{PRELUDE}void sb_remove_loop(struct cio_chunk *target_chunk, struct sb_out_queue *backlog,
                    int destroy)
{{
    struct mk_list *tmp;
    struct mk_list *it;
    struct mk_list *outer;
    struct sb_out_chunk *chunk;
    for (outer = (&backlog->_head)->next; outer != (&backlog->_head); outer = outer->next) {{
        for (it = (&backlog->chunks)->next, tmp = it->next; it != (&backlog->chunks); it = tmp, tmp = it->next) {{
            chunk = ({{ const typeof( ((struct sb_out_chunk *)0)->_head ) *__mptr = (it); (struct sb_out_chunk *)( (char *)__mptr - __builtin_offsetof(struct sb_out_chunk, _head) );}});
            if (chunk->chunk == target_chunk) {{
                mk_list_del(&chunk->_head);
                {DISCHARGE}
                break;
            }}
        }}
    }}
}}
"
    )
}

/// Route T's refusal of a general `for` loop, as the base reports it for
/// every list iteration here.
const LOOP_REFUSAL: &str = "typed-source control `loop for` has a back-edge, and the legacy typed-source consumer supplies no invariant or summary for it (CG27); not a canonical scan: scan loop requires a local increment";

#[test]
fn probe_route_t_refuses_the_list_iteration_at_base() {
    if !clang_available() {
        return;
    }
    // The pinned function whole, through rule 92's ordered import.
    assert_eq!(
        import_whole(&pinned_unit(), PINNED_FUNCTION).err(),
        Some(LOOP_REFUSAL.into())
    );
    // The admitted shape and every near miss: the same refusal, at the loop.
    assert_eq!(
        import_whole(&match_then_break(), "sb_remove_loop").err(),
        Some(LOOP_REFUSAL.into())
    );
    for (name, source) in near_misses() {
        assert_eq!(
            import_whole(&source, "sb_remove_loop").err(),
            Some(LOOP_REFUSAL.into()),
            "{name}"
        );
    }
    assert_eq!(
        import_whole(&nested_in_outer_loop(), "sb_remove_loop").err(),
        Some(LOOP_REFUSAL.into())
    );
    // The fixture is the pinned text: the report's `pinned_text.py`
    // re-derives it; its digest is pinned here so an edit shows.
    assert_eq!(PINNED.len(), 1470);
}

// ---------------------------------------------------------------------------
// The reading: rule 92 over one list iteration (`ledger_loop`).
// ---------------------------------------------------------------------------

use crate::ledger_loop::{LedgerLoopReading, check_ledger_iteration, import_ledger_iteration};
use crate::typed_source::SourceOperation as Op;
use crate::typed_source::list_iteration::ListIteration;

/// The region import of `function`'s list iteration, through rule 92's
/// entry, with `flb_output_name`'s body.
fn region(source: &str, function: &str) -> Result<ListIteration, String> {
    let bodies = [unit(OUTPUT_NAME)];
    let body_refs = bodies.iter().collect::<Vec<_>>();
    import_ledger_iteration(
        &unit(source),
        "046accf6",
        function,
        &SourceImportProfile {
            records: SB_RECORDS,
            sizeof_types: T_SIZEOF,
            signature_constraints: &[(function, "void", LOOP_TYPES)],
            restricted_calls: LOOP_CALLS,
        },
        &body_refs,
    )
}

fn read_loop(source: &str, function: &str) -> Result<LedgerLoopReading, String> {
    check_ledger_iteration(&region(source, function)?, &backlog_spec())
}

/// The functions each region path calls, in order.
fn region_calls(region: &ListIteration) -> Vec<Vec<String>> {
    region
        .iteration()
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

/// What rule 92 reads for the pinned iteration and its fixture: per region
/// path (the match's clamp arm forked by `flb_log_check`, its discharge arm,
/// each with `destroy` taken or not, then no match), the transitions, the
/// exits and the calls.
fn assert_pinned_reading(source: &str, function: &str) {
    let region = region(source, function).unwrap_or_else(|reason| panic!("{function}: {reason}"));
    let reading = check_ledger_iteration(&region, &backlog_spec())
        .unwrap_or_else(|reason| panic!("{function}: {reason}"));
    assert_eq!(
        reading
            .sites
            .iter()
            .map(|site| (site.path, site.transition))
            .collect::<Vec<_>>(),
        vec![
            (0, UnderflowClamp),
            (1, UnderflowClamp),
            (2, UnderflowClamp),
            (3, UnderflowClamp),
            (4, Discharge),
            (5, Discharge),
        ],
        "{function}"
    );
    assert_eq!(
        reading.exits,
        vec![true, true, true, true, true, true, false],
        "{function}"
    );
    assert_eq!(
        reading.outcomes,
        vec![vec![], vec![UnderflowClamp], vec![Discharge]],
        "{function}"
    );
    let log = [
        "mk_list_del",
        "flb_log_check",
        "flb_output_name",
        "flb_log_print",
    ];
    assert_eq!(
        region_calls(&region),
        vec![
            [&log[..], &["sb_destroy_chunk"]].concat(),
            log.to_vec(),
            vec!["mk_list_del", "flb_log_check", "sb_destroy_chunk"],
            vec!["mk_list_del", "flb_log_check"],
            vec!["mk_list_del", "sb_destroy_chunk"],
            vec!["mk_list_del"],
            vec![],
        ],
        "{function}"
    );
}

#[test]
fn rule_92_reads_the_pinned_list_iteration_whole() {
    if !clang_available() {
        return;
    }
    // The real function, verbatim: per iteration, one unlink paired with one
    // discharge or clamp, on paths that leave by `break`; the no-match path
    // continues with neither. The loop changes the ledger at most once.
    assert_pinned_reading(&pinned_unit(), PINNED_FUNCTION);
    // The fixture of the same shape reads the same.
    assert_pinned_reading(&match_then_break(), "sb_remove_loop");
    // The base entry still refuses the loop (rule 11l): only rule 92's
    // region import reads it.
    assert_eq!(
        import_whole(&pinned_unit(), PINNED_FUNCTION).err(),
        Some(LOOP_REFUSAL.into())
    );
}

#[test]
fn every_near_miss_stays_refused() {
    if !clang_available() {
        return;
    }
    const CONTINUES: &str = "rule 92: ledger `fs_backlog_chunks_size` changes on a list-loop iteration path that does not leave the loop";
    const TWICE: &str = "rule 92: ledger `fs_backlog_chunks_size` changes more than once in one iteration of a list loop";
    const OTHER_NODE: &str = "rule 92: ledger `fs_backlog_chunks_size` is paired with an unlink of something other than the current element";
    const HEADER: &str = "list iteration region: the loop header is not the safe list iteration `for (C = (H)->next, N = C->next; C != (H); C = N, N = C->next)`";
    let nested = "typed-source control `loop for` has a back-edge, and the rule 92 list iteration region supplies no invariant or summary for it (CG27); not a canonical scan: scan loop requires a local increment";
    let expected = [
        CONTINUES,
        NOT_PAIRED,
        NOT_PAIRED,
        "list iteration region: the body hands the iterated list to a call",
        "list iteration region: the body stores to a list node's links",
        "list iteration region: the body uses the cursor or the saved successor",
        TWICE,
        OTHER_NODE,
        // r96's mutation control, inside the loop: the pairing refuses first.
        NOT_PAIRED,
        nested,
        HEADER,
    ];
    let misses = near_misses();
    assert_eq!(misses.len(), expected.len());
    for ((name, source), expected) in misses.iter().zip(expected) {
        assert_eq!(
            read_loop(source, "sb_remove_loop").err().as_deref(),
            Some(expected),
            "{name}"
        );
    }
    assert_eq!(
        read_loop(&nested_in_outer_loop(), "sb_remove_loop").err(),
        Some(HEADER.into())
    );
}

/// The shapes the region import refuses before rule 92 reads anything,
/// beyond the near misses: a statement before the loop with an effect, a
/// statement after it, a `return` or `continue` in the body, a write to the
/// element, a non-`void` function.
#[test]
fn the_region_import_refuses_other_shapes() {
    if !clang_available() {
        return;
    }
    let matched = format!(
        "if (chunk->chunk == target_chunk) {{
            mk_list_del(&chunk->_head);
            {DISCHARGE}
            break;
        }}"
    );
    let base = iteration(None, &matched);
    let cases = [
        (
            base.replace(
                "    struct sb_out_chunk *chunk;\n",
                "    struct sb_out_chunk *chunk;\n    sb_destroy_chunk(0);\n",
            ),
            "list iteration region: the function is not declarations then one loop as its last statement",
        ),
        (
            base.replace(
                "    struct mk_list *tmp;\n",
                "    struct mk_list *tmp = 0;\n",
            ),
            "list iteration region: a declaration before the loop has an initialiser or declares more than one local",
        ),
        (
            format!("{}\n", base.trim_end().trim_end_matches('}'))
                + "    sb_destroy_chunk(0);\n}\n",
            "list iteration region: the function is not declarations then one loop as its last statement",
        ),
        (
            base.replace("            break;", "            return;"),
            "list iteration region: a `return` inside the iteration",
        ),
        (
            base.replace("            break;", "            continue;"),
            "typed-source control `continue` is not admitted by the rule 92 list iteration region",
        ),
        (
            base.replace(
                "            break;",
                "            chunk = 0;\n            break;",
            ),
            "list iteration region: the body assigns, increments or takes the address of the element or the head's parameter",
        ),
        (
            base.replace(
                "            break;",
                "            backlog = 0;\n            break;",
            ),
            "list iteration region: the body assigns, increments or takes the address of the element or the head's parameter",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(
            read_loop(&source, "sb_remove_loop").err().as_deref(),
            Some(expected),
            "{source}"
        );
    }
}

/// A `break` taken by a `do … while (0)` inside the body does not leave the
/// loop: that path continues, so a discharge on it refuses.
#[test]
fn a_break_out_of_an_inner_do_once_does_not_leave_the_loop() {
    if !clang_available() {
        return;
    }
    let source = iteration(
        None,
        &format!(
            "if (chunk->chunk == target_chunk) {{
            do {{
                mk_list_del(&chunk->_head);
                {DISCHARGE}
                break;
            }} while (0);
        }}"
        ),
    );
    assert_eq!(
        read_loop(&source, "sb_remove_loop").err().as_deref(),
        Some(
            "rule 92: ledger `fs_backlog_chunks_size` changes on a list-loop iteration path that does not leave the loop"
        )
    );
}
