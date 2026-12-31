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

//! Card W45-FB-LIST-FINITENESS-PREMISE (gateway rule 48): the list-length
//! bound driven through Clang. The prelude reproduces Monkey's list header
//! (`mk_list.h`: the traversal macros and the inline primitives), so a fixture
//! reads as the slice's loops do. Each refusal the rule names has a fixture.

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::list_length_bound::ListBound;
use qcore_c_gateway::loop_measure::{
    ListSelection, LoopFact, analyze_loop_measures_c11, analyze_loop_measures_c11_with,
};
use qcore_contract::list_finiteness::parse_list_finiteness_premises;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent rule-48 test: {reason}");
            false
        }
    }
}

const PRELUDE: &str = r#"
struct mk_list { struct mk_list *prev, *next; };
#define mk_list_foreach(curr, head) for( curr = (head)->next; curr != (head); curr = curr->next )
#define mk_list_foreach_safe(curr, n, head) \
    for (curr = (head)->next, n = curr->next; curr != (head); curr = n, n = curr->next)
#define mk_list_foreach_r(curr, head) for( curr = (head)->prev; curr != (head); curr = curr->prev )
#define container_of(ptr, type, member) ({ \
    const __typeof__( ((type *)0)->member ) *__mptr = (ptr); \
    (type *)( (char *)__mptr - __builtin_offsetof(type,member) );})
#define mk_list_entry( ptr, type, member ) container_of( ptr, type, member )
static inline void __mk_list_add(struct mk_list *_new, struct mk_list *prev,
                                 struct mk_list *next)
{
    next->prev = _new;
    _new->next = next;
    _new->prev = prev;
    prev->next = _new;
}
static inline void mk_list_add(struct mk_list *_new, struct mk_list *head)
{
    __mk_list_add(_new, head->prev, head);
}
static inline void mk_list_del(struct mk_list *entry)
{
    entry->prev->next = entry->next;
    entry->next->prev = entry->prev;
    entry->prev = 0;
    entry->next = 0;
}
static inline int mk_list_size(struct mk_list *head)
{
    int ret = 0;
    struct mk_list *it;
    for (it = head->next; it != head; it = it->next, ret++);
    return ret;
}
struct instance { int id; char name[16]; struct mk_list tasks; struct mk_list _head; };
struct config { int count; struct mk_list inputs; struct mk_list outputs; };
int strcmp(const char *, const char *);
void flb_log_print(int, const char *);
void flb_free(void *);
"#;

const DECLARED: &str = "quant list config.inputs |-> #finite;\n\
quant list config.outputs |-> #finite;\n\
quant list instance.tasks |-> #finite;\n";

fn loops_with(source: &str, name: &str, premises: Option<&ListSelection>) -> Vec<LoopFact> {
    let text = format!("{PRELUDE}{source}");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let report = analyze_loop_measures_c11_with(&unit, &[name.to_owned()], premises)
        .unwrap_or_else(|error| panic!("{source}: {error}"));
    report
        .function(name)
        .unwrap_or_else(|| panic!("no `{name}`"))
        .loops
        .clone()
}

fn declared() -> ListSelection {
    ListSelection::Declared(parse_list_finiteness_premises(DECLARED).unwrap())
}

fn outcomes(source: &str) -> Vec<Result<ListBound, (&'static str, String)>> {
    loops_with(source, "subject", Some(&declared()))
        .into_iter()
        .map(|fact| {
            let list = fact.list_bound.expect("a list outcome on every loop");
            match list.bound {
                Some(bound) => Ok(bound),
                None => Err((list.refusal.unwrap(), list.detail.unwrap_or_default())),
            }
        })
        .collect()
}

fn bound(source: &str) -> ListBound {
    let mut all = outcomes(source);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0)
        .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"))
}

fn refusal(source: &str) -> (&'static str, String) {
    let mut all = outcomes(source);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0).expect_err("a refusal")
}

/// `flb_output_get_instance`: a read-only traversal of a declared head.
#[test]
fn a_read_only_traversal_of_a_declared_head_is_bounded() {
    if !clang_available() {
        return;
    }
    let found = bound(
        "struct instance *subject(struct config *config, int id) {\n\
           struct mk_list *head; struct instance *ins;\n\
           mk_list_foreach(head, &config->outputs) {\n\
             ins = mk_list_entry(head, struct instance, _head);\n\
             if (ins->id == id) return ins;\n\
           }\n\
           return 0; }\n",
    );
    assert_eq!(found.list, "config.outputs");
    assert_eq!(found.head, "&config->outputs");
    assert_eq!(found.cursor, "head");
    assert_eq!(found.traversal, "plain");
    assert_eq!(found.direction, "next");
    assert_eq!(found.bound, "|config->outputs| at loop entry");
    assert_eq!(found.premise, "quant list config.outputs |-> #finite");
    assert!(found.frame_functions.is_empty(), "{found:?}");
}

/// `flb_task_running_count`: nested traversals, the inner one over a root the
/// outer body rebinds (stable in the inner loop), with a read-only inline
/// callee and a library call.
#[test]
fn nested_traversals_with_a_read_only_callee_are_bounded() {
    if !clang_available() {
        return;
    }
    let all = outcomes(
        "int subject(struct config *config) {\n\
           int total = 0; struct mk_list *head, *t; struct instance *ins;\n\
           mk_list_foreach(head, &config->inputs) {\n\
             ins = mk_list_entry(head, struct instance, _head);\n\
             if (strcmp(ins->name, \"x\") == 0) continue;\n\
             mk_list_foreach(t, &ins->tasks) { total += mk_list_size(&ins->tasks); }\n\
           }\n\
           return total; }\n",
    );
    assert_eq!(all.len(), 2, "{all:?}");
    let outer = all[0].as_ref().unwrap();
    assert_eq!(outer.list, "config.inputs");
    assert_eq!(outer.frame_functions, ["mk_list_size"]);
    assert_eq!(outer.frame_library, ["strcmp"]);
    let inner = all[1].as_ref().unwrap();
    assert_eq!(inner.list, "instance.tasks");
    assert_eq!(inner.head, "&ins->tasks");
}

/// `mk_list_foreach_safe` and the reverse traversal are the same family.
#[test]
fn the_safe_and_reverse_forms_are_bounded() {
    if !clang_available() {
        return;
    }
    let safe = bound(
        "int subject(struct config *config) {\n\
           struct mk_list *head, *tmp; int n = 0;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) { n++; }\n\
           return n; }\n",
    );
    assert_eq!(safe.traversal, "safe");
    let reverse = bound(
        "int subject(struct config *config) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach_r(head, &config->outputs) { n++; }\n\
           return n; }\n",
    );
    assert_eq!(reverse.direction, "prev");
}

#[test]
fn an_undeclared_head_is_refused() {
    if !clang_available() {
        return;
    }
    let (code, detail) = refusal(
        "int subject(struct instance *ins) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &ins->_head) { n++; }\n\
           return n; }\n",
    );
    assert_eq!(code, "premise-not-declared");
    assert!(detail.contains("instance._head"), "{detail}");
}

/// A rejected premise file declares nothing.
#[test]
fn a_rejected_premise_file_declares_nothing() {
    if !clang_available() {
        return;
    }
    let rejected = ListSelection::Rejected("line 1: not a declaration".into());
    let facts = loops_with(
        "int subject(struct config *config) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &config->outputs) { n++; }\n\
           return n; }\n",
        "subject",
        Some(&rejected),
    );
    let list = facts[0].list_bound.clone().unwrap();
    assert_eq!(list.refusal, Some("premise-not-declared"));
    assert!(list.detail.unwrap().contains("rejected"));
}

/// Without the selection the rows are rule 44's, byte for byte.
#[test]
fn without_premises_the_rows_are_rule_44s() {
    if !clang_available() {
        return;
    }
    let source = "int subject(struct config *config) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &config->outputs) { n++; }\n\
           for (int i = 0; i < 4; i++) n++;\n\
           return n; }\n";
    let text = format!("{PRELUDE}{source}");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let plain = analyze_loop_measures_c11(&unit, &["subject".to_owned()]).unwrap();
    let with = analyze_loop_measures_c11_with(&unit, &["subject".to_owned()], None).unwrap();
    assert_eq!(
        serde_json::to_string(&plain).unwrap(),
        serde_json::to_string(&with).unwrap()
    );
    assert!(
        !serde_json::to_string(&plain)
            .unwrap()
            .contains("list_bound")
    );
    // With the selection, rule 44's own fields are unchanged.
    let selected =
        analyze_loop_measures_c11_with(&unit, &["subject".to_owned()], Some(&declared())).unwrap();
    for (a, b) in plain.functions[0]
        .loops
        .iter()
        .zip(&selected.functions[0].loops)
    {
        assert_eq!(
            (a.line, a.kind, &a.measure, a.refusal),
            (b.line, b.kind, &b.measure, b.refusal)
        );
    }
    assert!(
        selected.functions[0].loops[1]
            .list_bound
            .as_ref()
            .unwrap()
            .refusal
            == Some("not-a-list-traversal")
    );
}

/// `sb_allocate_backlogs`: an insertion in the body writes links.
#[test]
fn an_insertion_in_the_frame_is_refused() {
    if !clang_available() {
        return;
    }
    let (code, detail) = refusal(
        "void subject(struct config *config, struct instance *fresh) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) { mk_list_add(&fresh->_head, &config->inputs); }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");
    assert!(
        detail.contains("__mk_list_add") || detail.contains("mk_list_add"),
        "{detail}"
    );
}

/// A non-safe unlink in the body, and a direct link write.
#[test]
fn an_unlink_or_a_link_write_is_refused() {
    if !clang_available() {
        return;
    }
    let (code, _) = refusal(
        "void subject(struct config *config) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) { mk_list_del(head); }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");
    let (code, detail) = refusal(
        "void subject(struct config *config, struct instance *e) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) { e->_head.next = head; }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");
    assert!(detail.contains("list pointer"), "{detail}");
    // A character write may alias a link.
    let (code, _) = refusal(
        "void subject(struct config *config, struct instance *e) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) { e->name[0] = 0; }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");
    // A record assignment may overwrite a node.
    let (code, _) = refusal(
        "void subject(struct config *config, struct instance *e, struct instance *f) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) { *e = *f; }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");
}

/// `flb_log_print` is defined in another unit.
#[test]
fn an_undefined_callee_is_refused() {
    if !clang_available() {
        return;
    }
    let (code, detail) = refusal(
        "void subject(struct config *config) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) { flb_log_print(1, \"x\"); }\n\
         }\n",
    );
    assert_eq!(code, "frame-callee-undefined");
    assert!(detail.contains("flb_log_print"), "{detail}");
    // Transitively, through a callee the unit defines.
    let (code, detail) = refusal(
        "static void report(void) { flb_free(0); }\n\
         void subject(struct config *config) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) { report(); }\n\
         }\n",
    );
    assert_eq!(code, "frame-callee-undefined");
    assert!(detail.contains("flb_free"), "{detail}");
}

/// A callee defined after its caller still establishes the frame.
#[test]
fn a_callee_defined_later_is_read() {
    if !clang_available() {
        return;
    }
    let found = bound(
        "static int weight(struct instance *e);\n\
         int subject(struct config *config) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &config->outputs) {\n\
             n += weight(mk_list_entry(head, struct instance, _head)); }\n\
           return n; }\n\
         static int weight(struct instance *e) { int w = e->id; w++; return w; }\n",
    );
    assert_eq!(found.frame_functions, ["weight"]);
}

#[test]
fn an_indirect_call_is_refused() {
    if !clang_available() {
        return;
    }
    let (code, _) = refusal(
        "void subject(struct config *config, void (*cb)(void)) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) { cb(); }\n\
         }\n",
    );
    assert_eq!(code, "frame-indirect-call");
}

#[test]
fn shape_refusals_are_named() {
    if !clang_available() {
        return;
    }
    // A formal list pointer is not a declared member.
    let (code, _) = refusal(
        "int subject(struct mk_list *tasks) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, tasks) { n++; }\n\
           return n; }\n",
    );
    assert_eq!(code, "head-not-member");
    // The root rebound in the body.
    let (code, _) = refusal(
        "int subject(struct config *config, struct config *other) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &config->outputs) { config = other; }\n\
           return n; }\n",
    );
    assert_eq!(code, "head-root-not-stable");
    // The cursor written in the body.
    let (code, _) = refusal(
        "int subject(struct config *config) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &config->outputs) { head = head->next; }\n\
           return n; }\n",
    );
    assert_eq!(code, "cursor-written");
    // A while loop over a list is not of the family.
    let (code, _) = refusal(
        "int subject(struct config *config) {\n\
           struct mk_list *head = config->outputs.next; int n = 0;\n\
           while (head != &config->outputs) { head = head->next; n++; }\n\
           return n; }\n",
    );
    assert_eq!(code, "not-a-list-traversal");
    // A label in the loop.
    let (code, _) = refusal(
        "int subject(struct config *config) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &config->outputs) { again: n++; if (n < 2) goto again; }\n\
           return n; }\n",
    );
    assert_eq!(code, "label-in-loop");
    // Inline assembly in the frame.
    let (code, _) = refusal(
        "static void fence(void) { __asm__ volatile(\"\" ::: \"memory\"); }\n\
         int subject(struct config *config) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &config->outputs) { fence(); }\n\
           return n; }\n",
    );
    assert_eq!(code, "opaque-control");
}

/// Card RUST-SIDE-CONTRACT-MIGRATION phase 2: the end-to-end mechanism. A
/// frame-effect fact kept in the testing-only crate `qcore-e2e-contracts`
/// reaches a real rule-48 run (Clang, the loop reader, the frame) when the
/// test binds it beside quirin-provider-libc's module; production's own
/// binding (`analyze_loop_measures_c11_with`) never sees it and refuses the
/// same loop.
#[test]
fn a_testing_only_fact_reaches_the_frame_end_to_end() {
    use qcore_c_gateway::list_length_bound::{LIBC_FRAME_EFFECTS, ReadOnlyLibrary};
    use qcore_c_gateway::loop_measure::analyze_loop_measures_c11_with_library;
    if !clang_available() {
        return;
    }
    let source = format!(
        "{PRELUDE}int {probe}(const char *, __SIZE_TYPE__);\n\
         int subject(struct config *config) {{\n\
           int n = 0; struct mk_list *head; struct instance *ins;\n\
           mk_list_foreach(head, &config->outputs) {{\n\
             ins = mk_list_entry(head, struct instance, _head);\n\
             n += {probe}(ins->name, 4);\n\
           }}\n\
           return n; }}\n",
        probe = qcore_e2e_contracts::PROBE_CALLEE
    );
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let functions = ["subject".to_owned()];
    let run = |library: Option<&ReadOnlyLibrary>| {
        let report = match library {
            Some(library) => analyze_loop_measures_c11_with_library(
                &unit,
                &functions,
                Some(&declared()),
                library,
            ),
            None => analyze_loop_measures_c11_with(&unit, &functions, Some(&declared())),
        }
        .unwrap();
        let mut loops = report.function("subject").unwrap().loops.clone();
        assert_eq!(loops.len(), 1);
        loops.remove(0).list_bound.expect("a list outcome")
    };
    let e2e =
        ReadOnlyLibrary::from_modules(&[LIBC_FRAME_EFFECTS, qcore_e2e_contracts::FRAME_EFFECTS]);
    assert_eq!(e2e.refusal(), None);
    let bounded = run(Some(&e2e));
    let bound = bounded.bound.expect("bounded under the testing-only fact");
    assert_eq!(bound.frame_library, [qcore_e2e_contracts::PROBE_CALLEE]);
    let production = run(None);
    assert_eq!(production.refusal, Some("frame-callee-undefined"));
    assert!(
        production
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains(qcore_e2e_contracts::PROBE_CALLEE)),
        "{production:?}"
    );
}

/// Card W45-FB-LIST-UNLINK-CURRENT-FRAME: `mk_list_foreach_safe` unlinking
/// the current cursor directly (`mk_list_del(head)`) is admitted.
#[test]
fn safe_traversal_unlinking_current_cursor_is_admitted() {
    if !clang_available() {
        return;
    }
    let found = bound(
        "void subject(struct config *config) {\n\
           struct mk_list *head, *tmp;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) { mk_list_del(head); }\n\
         }\n",
    );
    assert_eq!(found.list, "config.outputs");
    assert_eq!(found.traversal, "safe");
    assert_eq!(found.frame_functions, ["mk_list_del"]);
}

/// Card W45-FB-LIST-UNLINK-CURRENT-FRAME: `mk_list_foreach_safe` unlinking
/// the element `mk_list_entry` / `container_of` binds from the cursor is
/// admitted (assignment form, declaration-with-initializer form, conditional
/// unlink, and pair-delegating `__mk_list_del` helper).
#[test]
fn safe_traversal_unlinking_container_of_entry_is_admitted() {
    if !clang_available() {
        return;
    }
    let found = bound(
        "void subject(struct config *config) {\n\
           struct mk_list *head, *tmp; struct instance *e;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) {\n\
             e = mk_list_entry(head, struct instance, _head);\n\
             mk_list_del(&e->_head);\n\
           }\n\
         }\n",
    );
    assert_eq!(found.list, "config.outputs");
    assert_eq!(found.traversal, "safe");
    assert_eq!(found.frame_functions, ["mk_list_del"]);

    let conditional = bound(
        "void subject(struct config *config, int target) {\n\
           struct mk_list *head, *tmp;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) {\n\
             struct instance *e = mk_list_entry(head, struct instance, _head);\n\
             if (e->id == target) { mk_list_del(&e->_head); }\n\
           }\n\
         }\n",
    );
    assert_eq!(conditional.traversal, "safe");
    assert_eq!(conditional.frame_functions, ["mk_list_del"]);

    let delegated = bound(
        "static inline void __del_pair(struct mk_list *prev, struct mk_list *next) {\n\
           prev->next = next; next->prev = prev;\n\
         }\n\
         static inline void del_via_pair(struct mk_list *entry) {\n\
           __del_pair(entry->prev, entry->next);\n\
           entry->prev = (void *)0;\n\
           entry->next = (void *)0;\n\
         }\n\
         void subject(struct config *config) {\n\
           struct mk_list *head, *tmp; struct instance *e;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) {\n\
             e = mk_list_entry(head, struct instance, _head);\n\
             del_via_pair(&e->_head);\n\
           }\n\
         }\n",
    );
    assert_eq!(delegated.frame_functions, ["__del_pair", "del_via_pair"]);
}

/// Card W45-FB-LIST-UNLINK-CURRENT-FRAME: fail-closed refusals on non-`_safe`
/// unlinks, unlinking `tmp` or another node, rebinding `e`, wrong member,
/// double unlink, and insertions or direct link writes alongside unlink.
#[test]
fn unsafe_or_invalid_unlink_frames_are_refused() {
    if !clang_available() {
        return;
    }
    // Non-safe traversal unlinking current cursor.
    let (code, _) = refusal(
        "void subject(struct config *config) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) { mk_list_del(head); }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");

    // Non-safe traversal unlinking container_of entry.
    let (code, _) = refusal(
        "void subject(struct config *config) {\n\
           struct mk_list *head; struct instance *e;\n\
           mk_list_foreach(head, &config->outputs) {\n\
             e = mk_list_entry(head, struct instance, _head);\n\
             mk_list_del(&e->_head);\n\
           }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");

    // Safe traversal unlinking the saved successor `tmp`.
    let (code, _) = refusal(
        "void subject(struct config *config) {\n\
           struct mk_list *head, *tmp;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) { mk_list_del(tmp); }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");

    // Safe traversal binding `e` from `tmp` and unlinking `&e->_head`.
    let (code, _) = refusal(
        "void subject(struct config *config) {\n\
           struct mk_list *head, *tmp; struct instance *e;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) {\n\
             e = mk_list_entry(tmp, struct instance, _head);\n\
             mk_list_del(&e->_head);\n\
           }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");

    // Safe traversal rebinding `e` before unlinking.
    let (code, _) = refusal(
        "void subject(struct config *config, struct instance *other) {\n\
           struct mk_list *head, *tmp; struct instance *e;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) {\n\
             e = mk_list_entry(head, struct instance, _head);\n\
             e = other;\n\
             mk_list_del(&e->_head);\n\
           }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");

    // Safe traversal unlinking a different list member of `e`.
    let (code, _) = refusal(
        "void subject(struct config *config) {\n\
           struct mk_list *head, *tmp; struct instance *e;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) {\n\
             e = mk_list_entry(head, struct instance, _head);\n\
             mk_list_del(&e->tasks);\n\
           }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");

    // Safe traversal with an insertion alongside unlink.
    let (code, _) = refusal(
        "void subject(struct config *config, struct instance *fresh) {\n\
           struct mk_list *head, *tmp;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) {\n\
             mk_list_del(head);\n\
             mk_list_add(&fresh->_head, &config->inputs);\n\
           }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");

    // Safe traversal with a direct link write alongside unlink.
    let (code, _) = refusal(
        "void subject(struct config *config, struct instance *e) {\n\
           struct mk_list *head, *tmp;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) {\n\
             mk_list_del(head);\n\
             e->_head.next = head;\n\
           }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");

    // Safe traversal unlinking twice in the same iteration.
    let (code, _) = refusal(
        "void subject(struct config *config) {\n\
           struct mk_list *head, *tmp;\n\
           mk_list_foreach_safe(head, tmp, &config->outputs) {\n\
             mk_list_del(head);\n\
             mk_list_del(head);\n\
           }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-links");
}

/// Card W45-FB-LIST-HEAD-MEMBER-CHAIN: multi-hop member chains
/// `&ic->in->config->outputs` (and embedded `.` struct hops) are admitted
/// when `ic` is stable and the frame writes/addresses no intermediate pointer.
#[test]
fn multi_hop_member_chain_head_is_admitted_when_frame_preserves_chain() {
    if !clang_available() {
        return;
    }
    let found = bound(
        "struct input { int flags; struct config *config; };\n\
         struct chunk { struct input *in; };\n\
         struct instance *subject(struct chunk *ic, int id) {\n\
           struct mk_list *head; struct instance *ins;\n\
           mk_list_foreach(head, &ic->in->config->outputs) {\n\
             ic->in->flags += 1;\n\
             ins = mk_list_entry(head, struct instance, _head);\n\
             if (ins->id == id) return ins;\n\
           }\n\
           return 0;\n\
         }\n",
    );
    assert_eq!(found.list, "config.outputs");
    assert_eq!(found.head, "&ic->in->config->outputs");
    assert_eq!(found.bound, "|ic->in->config->outputs| at loop entry");
    assert_eq!(found.traversal, "plain");

    // Multi-hop chain combined with `_safe` unlink-current.
    let safe_unlink = bound(
        "struct input { struct config *config; };\n\
         struct chunk { struct input *in; };\n\
         void subject(struct chunk *ic) {\n\
           struct mk_list *head, *tmp;\n\
           mk_list_foreach_safe(head, tmp, &ic->in->config->outputs) {\n\
             mk_list_del(head);\n\
           }\n\
         }\n",
    );
    assert_eq!(safe_unlink.list, "config.outputs");
    assert_eq!(safe_unlink.head, "&ic->in->config->outputs");
    assert_eq!(safe_unlink.traversal, "safe");
    assert_eq!(safe_unlink.frame_functions, ["mk_list_del"]);

    // Embedded struct hop `&holder->embedded.outputs` and `&holder->embedded.cfg->outputs`.
    let embedded = bound(
        "struct holder { struct config embedded; };\n\
         int subject(struct holder *h) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &h->embedded.outputs) { n++; }\n\
           return n;\n\
         }\n",
    );
    assert_eq!(embedded.list, "config.outputs");
    assert_eq!(embedded.head, "&h->embedded.outputs");

    let mixed = bound(
        "struct mid { struct config *cfg; };\n\
         struct holder { struct mid sub; };\n\
         int subject(struct holder *h) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &h->sub.cfg->outputs) { n++; }\n\
           return n;\n\
         }\n",
    );
    assert_eq!(mixed.list, "config.outputs");
    assert_eq!(mixed.head, "&h->sub.cfg->outputs");
}

/// Card W45-FB-LIST-HEAD-MEMBER-CHAIN: fail-closed refusals when the loop body
/// or a callee writes or takes the address of an intermediate pointer field,
/// performs an indirect write to an intermediate pointer type, rebinds the
/// root, or traverses a volatile intermediate field.
#[test]
fn multi_hop_member_chain_head_refuses_when_intermediate_may_change() {
    if !clang_available() {
        return;
    }
    // Loop body writes `ic->in = other`.
    let (code, detail) = refusal(
        "struct input { struct config *config; };\n\
         struct chunk { struct input *in; };\n\
         void subject(struct chunk *ic, struct input *other) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &ic->in->config->outputs) { ic->in = other; }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-head");
    assert!(detail.contains("`in`"), "{detail}");

    // Loop body writes `ic->in->config = other`.
    let (code, detail) = refusal(
        "struct input { struct config *config; };\n\
         struct chunk { struct input *in; };\n\
         void subject(struct chunk *ic, struct config *other) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &ic->in->config->outputs) { ic->in->config = other; }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-head");
    assert!(detail.contains("`config`"), "{detail}");

    // Unit-defined callee writes `in->config = other`.
    let (code, detail) = refusal(
        "struct input { struct config *config; };\n\
         struct chunk { struct input *in; };\n\
         static void rebind_cfg(struct input *in, struct config *other) { in->config = other; }\n\
         void subject(struct chunk *ic, struct config *other) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &ic->in->config->outputs) { rebind_cfg(ic->in, other); }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-head");
    assert!(
        detail.contains("`config`") && detail.contains("`rebind_cfg`"),
        "{detail}"
    );

    // Loop body takes `&ic->in` (plain traversal).
    let (code, detail) = refusal(
        "struct input { struct config *config; };\n\
         struct chunk { struct input *in; };\n\
         static void observe(struct input **pp) { (void)pp; }\n\
         void subject(struct chunk *ic) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &ic->in->config->outputs) { observe(&ic->in); }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-head");
    assert!(detail.contains("`in`"), "{detail}");

    // Loop body takes `&ic->in` in a `_safe` traversal.
    let (code, detail) = refusal(
        "struct input { struct config *config; };\n\
         struct chunk { struct input *in; };\n\
         static void observe(struct input **pp) { (void)pp; }\n\
         void subject(struct chunk *ic) {\n\
           struct mk_list *head, *tmp;\n\
           mk_list_foreach_safe(head, tmp, &ic->in->config->outputs) { observe(&ic->in); }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-head");
    assert!(detail.contains("`in`"), "{detail}");

    // Indirect write `*pp = other` targeting `struct config *`.
    let (code, _) = refusal(
        "struct input { struct config *config; };\n\
         struct chunk { struct input *in; };\n\
         void subject(struct chunk *ic, struct config **pp, struct config *other) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &ic->in->config->outputs) { *pp = other; }\n\
         }\n",
    );
    assert_eq!(code, "frame-writes-head");

    // Root `ic` written in the body -> `head-root-not-stable`.
    let (code, _) = refusal(
        "struct input { struct config *config; };\n\
         struct chunk { struct input *in; };\n\
         void subject(struct chunk *ic, struct chunk *other) {\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &ic->in->config->outputs) { ic = other; }\n\
         }\n",
    );
    assert_eq!(code, "head-root-not-stable");

    // Volatile intermediate pointer field -> `head-not-member`.
    let (code, _) = refusal(
        "struct input { struct config * volatile config; };\n\
         struct chunk { struct input *in; };\n\
         void subject(struct chunk *ic) {\n\
           struct mk_list *head; int n = 0;\n\
           mk_list_foreach(head, &ic->in->config->outputs) { n++; }\n\
         }\n",
    );
    assert_eq!(code, "head-not-member");
}

/// Card W45-FB-LIST-EXTERNAL-CALLEE-FRAMES: cross-unit callee frame summaries
/// admit clean external helpers (direct and transitive), propagate link/head
/// writes across units, and refuse duplicate/ambiguous, weak/interposable, and
/// `static` (non-exported) external definitions fail-closed.
#[test]
fn cross_unit_external_callee_frames_compose_and_fail_closed() {
    use qcore_c_gateway::list_length_bound::{
        ExternalFrameEntry, ExternalFrameSummaries, extract_frame_summaries_c11,
    };
    use qcore_c_gateway::loop_measure::analyze_loop_measures_c11_with_external_frames;
    if !clang_available() {
        return;
    }

    let run_unit_a = |source: &str, external: &ExternalFrameSummaries| {
        let text = format!("{PRELUDE}{source}");
        let unit = C11TranslationUnit {
            source: &text,
            ..Default::default()
        };
        let report = analyze_loop_measures_c11_with_external_frames(
            &unit,
            &["subject".to_owned()],
            Some(&declared()),
            external,
        )
        .unwrap_or_else(|e| panic!("{source}: {e}"));
        let mut loops = report.function("subject").unwrap().loops.clone();
        assert_eq!(loops.len(), 1);
        loops.remove(0).list_bound.expect("list_bound")
    };

    let extract_unit = |source: &str| {
        let text = format!("{PRELUDE}{source}");
        let unit = C11TranslationUnit {
            source: &text,
            ..Default::default()
        };
        extract_frame_summaries_c11(&unit).unwrap_or_else(|e| panic!("{source}: {e}"))
    };

    // 1. Unit B defines read-only helper `check_item(struct instance *e)`.
    //    Unit A traverses list calling `check_item`: refused without external
    //    summaries, admitted with `extract_frame_summaries_c11` from Unit B.
    let unit_a_src = "int check_item(struct instance *e);\n\
         int subject(struct config *config) {\n\
           int total = 0; struct mk_list *head;\n\
           mk_list_foreach(head, &config->outputs) {\n\
             total += check_item(mk_list_entry(head, struct instance, _head));\n\
           }\n\
           return total;\n\
         }\n";
    let (code, _) = refusal(unit_a_src);
    assert_eq!(code, "frame-callee-undefined");

    let ext_b = extract_unit("int check_item(struct instance *e) { return e->id; }\n");
    assert!(matches!(
        ext_b.get("check_item"),
        Some(ExternalFrameEntry::Unique(_))
    ));
    let admitted = run_unit_a(unit_a_src, &ext_b);
    let b = admitted.bound.expect("admitted with Unit B summary");
    assert_eq!(b.list, "config.outputs");
    assert_eq!(b.frame_functions, ["check_item"]);

    // 2a. Unit B defines helper writing `->next` -> refused `frame-writes-links`.
    let ext_b_links = extract_unit(
        "int check_item(struct instance *e) { e->_head.next = 0; return e->id; }\n",
    );
    let refused_links = run_unit_a(unit_a_src, &ext_b_links);
    assert_eq!(refused_links.refusal, Some("frame-writes-links"));
    assert!(
        refused_links
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("`check_item`")),
        "{refused_links:?}"
    );

    // 2b. Unit B defines helper writing an intermediate head pointer field
    //     -> refused `frame-writes-head` when composed into Unit A.
    let chain_types = "struct input { struct config *config; };\n\
                       struct chunk { struct input *in; };\n";
    let unit_a_chain = format!(
        "{chain_types}\
         void rebind_cfg(struct input *in, struct config *other);\n\
         void subject(struct chunk *ic, struct config *other) {{\n\
           struct mk_list *head;\n\
           mk_list_foreach(head, &ic->in->config->outputs) {{ rebind_cfg(ic->in, other); }}\n\
         }}\n"
    );
    let ext_b_head = extract_unit(&format!(
        "{chain_types}\
         void rebind_cfg(struct input *in, struct config *other) {{ in->config = other; }}\n"
    ));
    let refused_head = run_unit_a(&unit_a_chain, &ext_b_head);
    assert_eq!(refused_head.refusal, Some("frame-writes-head"));
    assert!(
        refused_head
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("`config`") && d.contains("`rebind_cfg`")),
        "{refused_head:?}"
    );

    // 3. Transitive cross-unit chain (Unit A -> Unit B -> Unit C):
    //    admitted when all clean, refused if Unit C writes links.
    let ext_b_chain = extract_unit(
        "int leaf_score(struct instance *e);\n\
         int check_item(struct instance *e) { return leaf_score(e) + 1; }\n",
    );
    let ext_c_clean = extract_unit("int leaf_score(struct instance *e) { return e->id; }\n");
    let mut merged_clean = ext_b_chain.clone();
    merged_clean.merge(&ext_c_clean);
    let chain_ok = run_unit_a(unit_a_src, &merged_clean);
    let b_chain = chain_ok.bound.expect("transitive clean chain admitted");
    assert_eq!(b_chain.frame_functions, ["check_item", "leaf_score"]);

    let ext_c_dirty = extract_unit(
        "int leaf_score(struct instance *e) { e->_head.prev = 0; return e->id; }\n",
    );
    let mut merged_dirty = ext_b_chain.clone();
    merged_dirty.merge(&ext_c_dirty);
    let chain_dirty = run_unit_a(unit_a_src, &merged_dirty);
    assert_eq!(chain_dirty.refusal, Some("frame-writes-links"));
    assert!(
        chain_dirty
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("`leaf_score`")),
        "{chain_dirty:?}"
    );

    // 4. Duplicate/ambiguous definition across Unit B and Unit B2 -> refused
    //    fail-closed (`frame-callee-undefined`).
    let ext_b2 = extract_unit("int check_item(struct instance *e) { return e->id + 2; }\n");
    let mut merged_dup = ext_b.clone();
    merged_dup.merge(&ext_b2);
    assert!(matches!(
        merged_dup.get("check_item"),
        Some(ExternalFrameEntry::Ambiguous(_))
    ));
    let dup_refused = run_unit_a(unit_a_src, &merged_dup);
    assert_eq!(dup_refused.refusal, Some("frame-callee-undefined"));

    // 5. `static` helper in Unit B is NOT exported to Unit A -> refused fail-closed.
    let ext_b_static = extract_unit(
        "static int check_item(struct instance *e) { return e->id; }\n\
         int unrelated_export(void) { return 0; }\n",
    );
    assert_eq!(ext_b_static.get("check_item"), None);
    let static_refused = run_unit_a(unit_a_src, &ext_b_static);
    assert_eq!(static_refused.refusal, Some("frame-callee-undefined"));

    // 6. Weak (interposable) external definition in Unit B -> refused fail-closed.
    let ext_b_weak = extract_unit(
        "__attribute__((weak)) int check_item(struct instance *e) { return e->id; }\n",
    );
    assert!(matches!(
        ext_b_weak.get("check_item"),
        Some(ExternalFrameEntry::Interposable(_))
    ));
    let weak_refused = run_unit_a(unit_a_src, &ext_b_weak);
    assert_eq!(weak_refused.refusal, Some("frame-callee-undefined"));
}
