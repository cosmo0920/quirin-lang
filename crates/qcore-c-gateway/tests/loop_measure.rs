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

//! Card W45-FB-ENGINE-PROGRESS-MEASURE (gateway rule 44): the loop-measure
//! fact driven through Clang. The accepting fixtures reproduce the slice's
//! three shapes (`handle_output_events` :909, `flb_input_chunk_get_direct_routes`
//! :2286, `flb_task_create` :652); each refusal shape the rule names has its
//! own fixture. Every source is self-contained, so no target header is needed.

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, map_preprocessed_lines, validate_unrestricted_c11,
};
use qcore_c_gateway::loop_measure::{
    BoundKind, FunctionMeasures, LoopFact, analyze_loop_measures_c11,
    analyze_loop_measures_c11_with_non_retaining, analyze_loop_measures_preprocessed,
    check_non_retaining_out_params_c11,
};

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent rule-44 test: {reason}");
            false
        }
    }
}

// Target-neutral widths: Clang's own `__SIZE_TYPE__`/`__UINT64_TYPE__` are
// `unsigned long` on LP64 and `unsigned long long` on LLP64 (Windows), so the
// prelude never redefines a builtin type differently from the target.
const PRELUDE: &str = "typedef __SIZE_TYPE__ size_t;\n\
typedef unsigned short uint16_t;\n\
typedef unsigned char uint8_t;\n\
typedef __UINT64_TYPE__ uint64_t;\n\
int use(int);\n\
int take(int *);\n";

fn function(source: &str, name: &str) -> FunctionMeasures {
    let text = format!("{PRELUDE}{source}");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let report = analyze_loop_measures_c11(&unit, &[name.to_owned()])
        .unwrap_or_else(|error| panic!("{source}: {error}"));
    assert_eq!(report.functions.len(), 1, "only the selected function");
    report
        .function(name)
        .unwrap_or_else(|| panic!("no `{name}` in {source}"))
        .clone()
}

fn only_loop(source: &str) -> LoopFact {
    let function = function(source, "subject");
    assert_eq!(function.loops.len(), 1, "{function:?}");
    function.loops[0].clone()
}

fn refusal(source: &str) -> &'static str {
    let fact = only_loop(source);
    assert!(fact.measure.is_none(), "{fact:?}");
    fact.refusal.expect("a named refusal")
}

fn measured(source: &str) -> qcore_c_gateway::loop_measure::Measure {
    let fact = only_loop(source);
    assert!(fact.refusal.is_none(), "{fact:?}");
    fact.measure.expect("a measure")
}

#[test]
fn the_output_event_batch_is_bounded_by_its_array_count() {
    if !clang_available() {
        return;
    }
    // handle_output_events, flb_engine.c:909: the macro constant is the
    // array's extent in Clang's type.
    let measure = measured(
        "#define FLB_ENGINE_OUTPUT_EVENT_BATCH_SIZE 1\n\
         int subject(size_t limit) {\n\
             uint64_t values[FLB_ENGINE_OUTPUT_EVENT_BATCH_SIZE];\n\
             size_t index;\n\
             int result = 0;\n\
             for (index = 0 ;\n\
                  index < limit &&\n\
                  index < (sizeof(values) / sizeof(values[0])) ;\n\
                  index++) {\n\
                 if (values[index] == 0) {\n\
                     break;\n\
                 }\n\
                 result = use((int) values[index]);\n\
             }\n\
             return result;\n\
         }\n",
    );
    assert_eq!(measure.bound_kind, BoundKind::Constant);
    assert_eq!(measure.bound, "1");
    assert_eq!(measure.max_iterations, 1);
    assert_eq!(measure.init, 0);
    assert_eq!(measure.counter, "index");
    assert_eq!(measure.measure, "1 - index");
    // `limit` is a stable formal too: two conjuncts admitted, the smaller kept.
    assert_eq!(measure.admitted_conjuncts, 2);
}

#[test]
fn the_stored_route_count_is_a_stable_uint16_local() {
    if !clang_available() {
        return;
    }
    // flb_input_chunk_get_direct_routes, flb_input_chunk.c:2286.
    let measure = measured(
        "int subject(const unsigned char *data, int *out) {\n\
             int index;\n\
             uint16_t stored_count;\n\
             index = 0;\n\
             stored_count = 0;\n\
             stored_count = (uint16_t) ((data[0] << 8) | data[1]);\n\
             if (stored_count == 0) {\n\
                 return 0;\n\
             }\n\
             for (index = 0; index < stored_count; index++) {\n\
                 out[index] = use(index);\n\
             }\n\
             return index;\n\
         }\n",
    );
    assert_eq!(measure.bound_kind, BoundKind::StableLocal);
    assert_eq!(measure.bound, "stored_count");
    assert_eq!(measure.max_iterations, 65_535);
    assert_eq!(measure.measure, "stored_count - index");
}

#[test]
fn an_address_taken_int_bound_is_refused() {
    if !clang_available() {
        return;
    }
    // flb_task_create, flb_task.c:652: `direct_output_count`'s address is
    // passed to a callee before the loop, and the body calls others.
    assert_eq!(
        refusal(
            "int subject(void) {\n\
                 int direct_output_count = 0;\n\
                 int direct_output_index;\n\
                 if (take(&direct_output_count) == 0 && direct_output_count > 0) {\n\
                     for (direct_output_index = 0;\n\
                          direct_output_index < direct_output_count;\n\
                          direct_output_index++) {\n\
                         if (use(direct_output_index) != 0) {\n\
                             break;\n\
                         }\n\
                     }\n\
                 }\n\
                 return 0;\n\
             }\n"
        ),
        "bound-address-taken"
    );
}

#[test]
fn an_address_taken_narrow_bound_is_bounded_by_its_type() {
    if !clang_available() {
        return;
    }
    let measure = measured(
        "int take16(uint16_t *);\n\
         int subject(void) {\n\
             uint16_t count = 0;\n\
             int i;\n\
             take16(&count);\n\
             for (i = 0; i < count; i++) { use(i); }\n\
             return 0;\n\
         }\n",
    );
    assert_eq!(measure.bound_kind, BoundKind::TypeRange);
    assert_eq!(measure.max_iterations, 65_535);
}

#[test]
fn constants_through_clang() {
    if !clang_available() {
        return;
    }
    let macro_bound = measured(
        "#define N 10\nint subject(void) { int s = 0; for (int i = 2; i < N; i++) s += use(i); return s; }\n",
    );
    assert_eq!(
        (macro_bound.bound_kind, macro_bound.max_iterations),
        (BoundKind::Constant, 8)
    );
    assert_eq!(macro_bound.init, 2);
    let enumerator = measured(
        "enum { PASSES = 2 };\nint subject(void) { int p; for (p = 0; p < PASSES; ++p) use(p); return 0; }\n",
    );
    assert_eq!(
        (enumerator.bound.as_str(), enumerator.max_iterations),
        ("2", 2)
    );
    // c0 >= B: the measure is 0.
    let empty =
        measured("int subject(void) { int i; for (i = 5; i < 3; i++) use(i); return 0; }\n");
    assert_eq!(empty.max_iterations, 0);
}

#[test]
fn a_narrow_field_bounds_by_its_type() {
    if !clang_available() {
        return;
    }
    let measure = measured(
        "struct view { uint16_t count; };\n\
         int subject(struct view *v) { int i; for (i = 0; i < v->count; i++) use(i); return 0; }\n",
    );
    assert_eq!(measure.bound_kind, BoundKind::TypeRange);
    assert_eq!(measure.max_iterations, 65_535);
}

#[test]
fn early_exits_and_continue_are_admitted() {
    if !clang_available() {
        return;
    }
    let measure = measured(
        "int subject(int n) {\n\
             int i;\n\
             for (i = 0; i < n; i++) {\n\
                 if (use(i) == 1) continue;\n\
                 if (use(i) == 2) break;\n\
                 if (use(i) == 3) goto out;\n\
                 if (use(i) == 4) return 1;\n\
             }\n\
         out:\n\
             return 0;\n\
         }\n",
    );
    assert_eq!(measure.bound_kind, BoundKind::StableLocal);
    assert_eq!(measure.max_iterations, 2_147_483_647);
}

#[test]
fn a_wrapping_counter_is_refused() {
    if !clang_available() {
        return;
    }
    assert_eq!(
        refusal(
            "int subject(void) { unsigned char i; for (i = 0; i < 300; i++) use(i); return 0; }\n"
        ),
        "counter-may-wrap"
    );
    assert_eq!(
        refusal(
            "int subject(uint16_t n) { uint8_t i; for (i = 0; i < n; i++) use(i); return 0; }\n"
        ),
        "counter-may-wrap"
    );
}

#[test]
fn a_written_bound_is_refused() {
    if !clang_available() {
        return;
    }
    assert_eq!(
        refusal("int subject(int n) { int i; for (i = 0; i < n; i++) n = use(n); return 0; }\n"),
        "bound-written-in-loop"
    );
}

#[test]
fn an_address_taken_counter_is_refused() {
    if !clang_available() {
        return;
    }
    assert_eq!(
        refusal(
            "int subject(void) { int i; take(&i); for (i = 0; i < 10; i++) use(i); return 0; }\n"
        ),
        "counter-address-taken"
    );
}

#[test]
fn a_double_increment_is_refused() {
    if !clang_available() {
        return;
    }
    assert_eq!(
        refusal(
            "int subject(void) { int i; for (i = 0; i < 10; i++) { use(i); i++; } return 0; }\n"
        ),
        "counter-written-in-loop"
    );
    assert_eq!(
        refusal("int subject(void) { int i; for (i = 0; i < 10; i += 2) use(i); return 0; }\n"),
        "step-not-increment"
    );
}

#[test]
fn a_non_less_than_test_is_refused() {
    if !clang_available() {
        return;
    }
    for test in ["i <= 10", "i != 10", "10 > i", "use(i)"] {
        assert_eq!(
            refusal(&format!(
                "int subject(void) {{ int i; for (i = 0; {test}; i++) use(i); return 0; }}\n"
            )),
            "test-not-less-than",
            "{test}"
        );
    }
}

#[test]
fn the_other_refusal_shapes() {
    if !clang_available() {
        return;
    }
    let cases = [
        // A converting comparison: `int` against `size_t`.
        (
            "int subject(size_t n) { int i; for (i = 0; i < n; i++) use(i); return 0; }\n",
            "comparison-converts",
        ),
        // A static counter.
        (
            "int subject(void) { static int i; for (i = 0; i < 10; i++) use(i); return 0; }\n",
            "counter-not-local-integer",
        ),
        // A field bound of a wide type.
        (
            "struct c { int size; };\nint subject(struct c *c) { int i; for (i = 0; i < c->size; i++) use(i); return 0; }\n",
            "bound-not-stable",
        ),
        (
            "int subject(int n) { int i; for (i = n; i < 10; i++) use(i); return 0; }\n",
            "init-not-constant",
        ),
        (
            "int subject(void) { int i; for (i = 0; i < 10; i++) { again: if (use(i)) goto again; } return 0; }\n",
            "label-in-loop",
        ),
        (
            "int vfork(void);\nint subject(void) { int i; vfork(); for (i = 0; i < 10; i++) use(i); return 0; }\n",
            "opaque-control",
        ),
        // A `case` of an outer switch inside the loop (Duff's device).
        (
            "int subject(int k) { int i = 0; switch (k) { case 0: for (i = 0; i < 4; i++) { case 1: use(i); } } return i; }\n",
            "label-in-loop",
        ),
    ];
    for (source, code) in cases {
        assert_eq!(refusal(source), code, "{source}");
    }
}

#[test]
fn the_slice_refusing_controls_have_no_counter() {
    if !clang_available() {
        return;
    }
    // cb_queue_chunks (sb.c:611), ipow (flb_scheduler.c:237) and
    // random_uniform (flb_scheduler.c:106): no counted `for` loop.
    let ipow = "int subject(int base, int exp) {\n\
                    int result = 1;\n\
                    while (exp) {\n\
                        if (exp & 1) result *= base;\n\
                        exp >>= 1;\n\
                        base *= base;\n\
                    }\n\
                    return result;\n\
                }\n";
    let random = "int rand(void);\n\
                  int subject(int min, int max) {\n\
                      int range = max - min + 1;\n\
                      int copies = 2147483647 / range;\n\
                      int limit = range * copies;\n\
                      int value;\n\
                      do { value = rand(); } while (value < 0 || value >= limit);\n\
                      return min + value / copies;\n\
                  }\n";
    let queue = "struct node { struct node *next; };\n\
                 int subject(struct node *head) {\n\
                     while (head != 0) { if (use(1) < 0) continue; head = head->next; }\n\
                     return 0;\n\
                 }\n";
    for source in [ipow, random, queue] {
        let fact = only_loop(source);
        assert_eq!(fact.refusal, Some("no-counter"), "{source}");
        assert!(fact.measure.is_none());
    }
}

#[test]
fn a_macro_loop_is_placed_at_its_use() {
    if !clang_available() {
        return;
    }
    let text = format!(
        "{PRELUDE}#define EACH(i, n) for (i = 0; i < n; i++)\n\
         int subject(void) {{\n\
             int i;\n\
             EACH(i, 4) use(i);\n\
             while (use(0)) {{}}\n\
             return 0;\n\
         }}\n"
    );
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let preprocessed = validate_unrestricted_c11(&unit).expect("preprocessed");
    let report = analyze_loop_measures_preprocessed(&preprocessed, &unit, &["subject".to_owned()])
        .expect("facts");
    let function = report.function("subject").expect("subject");
    // A fact's line indexes the preprocessed text; the gateway's line map
    // presents it at the original line: the prelude is six lines, the macro
    // use is on line 10 and the `while` on line 11.
    let map = map_preprocessed_lines(&unit, &preprocessed);
    let lines = function
        .loops
        .iter()
        .map(|fact| {
            let line = usize::try_from(fact.line.expect("a line")).expect("a line");
            (map.present(line, "input"), fact.kind)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        lines,
        vec![
            (Some("input:10".to_owned()), "for"),
            (Some("input:11".to_owned()), "while")
        ]
    );
    assert_eq!(
        function.loops[0].measure.as_ref().map(|m| m.max_iterations),
        Some(4)
    );
}

#[test]
fn right_shift_ipow_with_checked_precondition_is_bounded_by_bit_width() {
    if !clang_available() {
        return;
    }
    // W45-FB-MEASURE-SHIFT-PRECONDITION: ipow (flb_scheduler.c:237) with a
    // checked `exp >= 0` early-return guard.
    let measure = measured(
        "int subject(int base, int exp) {\n\
             int result = 1;\n\
             if (exp < 0) {\n\
                 return 0;\n\
             }\n\
             while (exp) {\n\
                 if (exp & 1) result *= base;\n\
                 exp >>= 1;\n\
                 base *= base;\n\
             }\n\
             return result;\n\
         }\n",
    );
    assert_eq!(measure.bound_kind, BoundKind::RightShift);
    assert_eq!(measure.counter, "exp");
    assert_eq!(measure.max_iterations, 32);

    // Enclosing `if (exp >= 0)` guard and `while (exp > 0)` with `exp = exp >> 1`.
    let enclosed = measured(
        "int subject(int base, int exp) {\n\
             int result = 1;\n\
             if (exp >= 0) {\n\
                 while (exp > 0) {\n\
                     if (exp & 1) result *= base;\n\
                     exp = exp >> 1;\n\
                     base *= base;\n\
                 }\n\
             }\n\
             return result;\n\
         }\n",
    );
    assert_eq!(enclosed.bound_kind, BoundKind::RightShift);
    assert_eq!(enclosed.max_iterations, 32);

    // Shift by k = 2 halves the bound: ceil(32 / 2) = 16.
    let shift2 = measured(
        "int subject(int exp) {\n\
             int steps = 0;\n\
             if (exp < 0) return 0;\n\
             while (exp) {\n\
                 steps++;\n\
                 exp >>= 2;\n\
             }\n\
             return steps;\n\
         }\n",
    );
    assert_eq!(shift2.bound_kind, BoundKind::RightShift);
    assert_eq!(shift2.max_iterations, 16);
}

#[test]
fn right_shift_unsigned_counter_needs_no_precondition() {
    if !clang_available() {
        return;
    }
    let u32_measure = measured(
        "int subject(int base, unsigned int exp) {\n\
             int result = 1;\n\
             while (exp) {\n\
                 if (exp & 1) result *= base;\n\
                 exp >>= 1;\n\
                 base *= base;\n\
             }\n\
             return result;\n\
         }\n",
    );
    assert_eq!(u32_measure.bound_kind, BoundKind::RightShift);
    assert_eq!(u32_measure.max_iterations, 32);

    let u64_measure = measured(
        "int subject(uint64_t exp) {\n\
             int steps = 0;\n\
             while (exp > 0) {\n\
                 steps++;\n\
                 exp = exp >> 1;\n\
             }\n\
             return steps;\n\
         }\n",
    );
    assert_eq!(u64_measure.bound_kind, BoundKind::RightShift);
    assert_eq!(u64_measure.max_iterations, 64);
}

#[test]
fn right_shift_signed_without_precondition_or_with_body_write_is_refused() {
    if !clang_available() {
        return;
    }
    // Signed `exp` without precondition: refused fail-closed.
    let unguarded = only_loop(
        "int subject(int base, int exp) {\n\
             int result = 1;\n\
             while (exp) {\n\
                 if (exp & 1) result *= base;\n\
                 exp >>= 1;\n\
                 base *= base;\n\
             }\n\
             return result;\n\
         }\n",
    );
    assert!(unguarded.measure.is_none());
    assert_eq!(unguarded.refusal, Some("no-counter"));
    assert!(
        unguarded
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("precondition")),
        "{unguarded:?}"
    );

    // Precondition invalidated by an intervening write before the loop: refused.
    assert_eq!(
        refusal(
            "int subject(int exp) {\n\
                 if (exp < 0) return 0;\n\
                 exp = use(exp);\n\
                 while (exp) {\n\
                     exp >>= 1;\n\
                 }\n\
                 return 0;\n\
             }\n"
        ),
        "no-counter"
    );

    // Extra write to `exp` inside the loop body: refused.
    assert_eq!(
        refusal(
            "int subject(int base, int exp) {\n\
                 if (exp < 0) return 0;\n\
                 while (exp) {\n\
                     if (base == 0) exp = 1;\n\
                     exp >>= 1;\n\
                 }\n\
                 return 0;\n\
             }\n"
        ),
        "counter-written-in-loop"
    );

    // `continue` before the right-shift step may skip halving: refused.
    assert_eq!(
        refusal(
            "int subject(unsigned int exp) {\n\
                 while (exp) {\n\
                     if (use((int) exp)) continue;\n\
                     exp >>= 1;\n\
                 }\n\
                 return 0;\n\
             }\n"
        ),
        "no-counter"
    );
}

#[test]
fn escaped_bound_with_non_retaining_out_param_is_admitted() {
    if !clang_available() {
        return;
    }
    // W45-FB-MEASURE-ESCAPED-BOUND-PREMISE: `get_count(&bound)` only stores
    // through its out-parameter (with an optional null check) and never
    // retains/copies the pointer, so `bound` is invariant across the loop.
    let measure = measured(
        "int get_count(int *out) {\n\
             if (out != 0) {\n\
                 *out = 42;\n\
             }\n\
             return 0;\n\
         }\n\
         int subject(void) {\n\
             int bound = 0;\n\
             int i;\n\
             get_count(&bound);\n\
             for (i = 0; i < bound; i++) {\n\
                 use(i);\n\
             }\n\
             return 0;\n\
         }\n",
    );
    assert_eq!(measure.bound_kind, BoundKind::StableLocal);
    assert_eq!(measure.bound, "bound");
    assert_eq!(measure.counter, "i");
    assert_eq!(measure.measure, "bound - i");
    assert_eq!(measure.max_iterations, 2_147_483_647);

    // Callee defined after caller (forward-declared): still verified and admitted.
    let forward = measured(
        "int get_count_later(int *out);\n\
         int subject(void) {\n\
             int bound = 0;\n\
             int i;\n\
             if (get_count_later(&bound) == 0 && bound > 0) {\n\
                 for (i = 0; i < bound; i++) {\n\
                     use(i);\n\
                 }\n\
             }\n\
             return 0;\n\
         }\n\
         int get_count_later(int *out) {\n\
             if (!out) return -1;\n\
             *out = 7;\n\
             return 0;\n\
         }\n",
    );
    assert_eq!(forward.bound_kind, BoundKind::StableLocal);
    assert_eq!(forward.bound, "bound");
}

#[test]
fn escaped_bound_cross_unit_checked_premise_is_admitted() {
    if !clang_available() {
        return;
    }
    // Cross-unit flow (flb_task_create -> flb_input_chunk_get_direct_routes):
    // verify callee in its own TU, then pass checked NonRetainingOutParams.
    let callee_src = format!(
        "{PRELUDE}\
         int get_direct_routes(const unsigned char *data, int *direct_output_count) {{\n\
             uint16_t stored = (uint16_t) data[0];\n\
             if (direct_output_count != 0) {{\n\
                 *direct_output_count = stored;\n\
             }}\n\
             return 0;\n\
         }}\n"
    );
    let callee_unit = C11TranslationUnit {
        source: &callee_src,
        ..Default::default()
    };
    let checked = check_non_retaining_out_params_c11(&callee_unit).expect("checked callee");
    assert!(
        checked
            .get("get_direct_routes")
            .is_some_and(|params| params.contains(&1)),
        "{checked:?}"
    );

    let caller_src = format!(
        "{PRELUDE}\
         int get_direct_routes(const unsigned char *data, int *direct_output_count);\n\
         int subject(const unsigned char *data) {{\n\
             int direct_output_count = 0;\n\
             int i;\n\
             if (get_direct_routes(data, &direct_output_count) == 0 && direct_output_count > 0) {{\n\
                 for (i = 0; i < direct_output_count; i++) {{\n\
                     use(i);\n\
                 }}\n\
             }}\n\
             return 0;\n\
         }}\n"
    );
    let caller_unit = C11TranslationUnit {
        source: &caller_src,
        ..Default::default()
    };
    // Without the checked cross-unit premise: refused fail-closed.
    let refused = analyze_loop_measures_c11(&caller_unit, &["subject".to_owned()])
        .expect("refused without premise");
    assert_eq!(
        refused.function("subject").unwrap().loops[0].refusal,
        Some("bound-address-taken")
    );
    // With the checked cross-unit premise: admitted.
    let admitted = analyze_loop_measures_c11_with_non_retaining(
        &caller_unit,
        &["subject".to_owned()],
        None,
        &checked,
    )
    .expect("admitted with premise");
    let m = admitted.function("subject").unwrap().loops[0]
        .measure
        .as_ref()
        .expect("measure");
    assert_eq!(m.bound_kind, BoundKind::StableLocal);
    assert_eq!(m.bound, "direct_output_count");
}

#[test]
fn escaped_bound_retaining_external_or_in_loop_is_refused() {
    if !clang_available() {
        return;
    }
    // Retaining callee (`*slot = out;`): refused fail-closed.
    assert_eq!(
        refusal(
            "static int *saved_slot;\n\
             int get_count_retaining(int *out) {\n\
                 int **slot = &saved_slot;\n\
                 *out = 10;\n\
                 *slot = out;\n\
                 return 0;\n\
             }\n\
             int subject(void) {\n\
                 int bound = 0;\n\
                 int i;\n\
                 get_count_retaining(&bound);\n\
                 for (i = 0; i < bound; i++) {\n\
                     use(i);\n\
                 }\n\
                 return 0;\n\
             }\n"
        ),
        "bound-address-taken"
    );

    // Callee forwarding `out` to another function: refused fail-closed.
    assert_eq!(
        refusal(
            "int get_count_forwarding(int *out) {\n\
                 *out = 10;\n\
                 return take(out);\n\
             }\n\
             int subject(void) {\n\
                 int bound = 0;\n\
                 int i;\n\
                 get_count_forwarding(&bound);\n\
                 for (i = 0; i < bound; i++) {\n\
                     use(i);\n\
                 }\n\
                 return 0;\n\
             }\n"
        ),
        "bound-address-taken"
    );

    // Unconfirmed external callee `ext_get_count(&bound)`: refused fail-closed.
    assert_eq!(
        refusal(
            "int ext_get_count(int *out);\n\
             int subject(void) {\n\
                 int bound = 0;\n\
                 int i;\n\
                 ext_get_count(&bound);\n\
                 for (i = 0; i < bound; i++) {\n\
                     use(i);\n\
                 }\n\
                 return 0;\n\
             }\n"
        ),
        "bound-address-taken"
    );

    // `&bound` taken inside the loop body (even for a non-retaining callee):
    // refused fail-closed with `bound-address-taken`.
    assert_eq!(
        refusal(
            "int get_count(int *out) {\n\
                 *out = 10;\n\
                 return 0;\n\
             }\n\
             int subject(void) {\n\
                 int bound = 5;\n\
                 int i;\n\
                 for (i = 0; i < bound; i++) {\n\
                     get_count(&bound);\n\
                     use(i);\n\
                 }\n\
                 return 0;\n\
             }\n"
        ),
        "bound-address-taken"
    );

    // `&bound` also assigned to a local pointer: refused fail-closed.
    assert_eq!(
        refusal(
            "int get_count(int *out) {\n\
                 *out = 10;\n\
                 return 0;\n\
             }\n\
             int subject(void) {\n\
                 int bound = 0;\n\
                 int *p = &bound;\n\
                 int i;\n\
                 get_count(p);\n\
                 for (i = 0; i < bound; i++) {\n\
                     use(i);\n\
                 }\n\
                 return 0;\n\
             }\n"
        ),
        "bound-address-taken"
    );
}
