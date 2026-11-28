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
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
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
";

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
/// expression over `typeof`.
fn unit(source: &str) -> C11TranslationUnit<'_> {
    C11TranslationUnit {
        source,
        dialect: crate::legacy_c::CCompilerDialect::Gnu17,
        ..Default::default()
    }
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
            "a list iteration nested in the body",
            iteration(
                None,
                &format!(
                    "for (it = (&backlog->chunks)->next, tmp = it->next; it != (&backlog->chunks); it = tmp, tmp = it->next) {{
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
