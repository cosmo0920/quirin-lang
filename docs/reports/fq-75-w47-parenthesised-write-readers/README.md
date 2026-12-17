# FQ-75: W47-PARENTHESISED-WRITE-READERS

This card covers matrix follow-up `W47-PARENTHESISED-WRITE-READERS`. It was
registered by W47-LEXICAL-CLOSURE-NESTED-ASSIGNMENT and triaged by FT-2
(Batch P, effort S, area gateway). USER DIRECTION 2026-12-13: one card per
remaining named follow-up. Base `892c0d37b`. Gateway rule **10o** (amended),
Lean module `QCore.ParenthesisedWriteReaders`. A soundness card: a monotone
refusal.

## Increment

**FQ-75 (gateway rule 10o amended).** Several readers decide that a name is
never written by looking at the tokens next to it: `x =`, `x op=`, `x ++`,
`& x`. The macro-expanded spellings `( x ) = …`, `( x ) op= …`, `( x ) ++`,
`++ ( x )` and `& ( x )` put a `)` or `(` there, so those readers missed the
write. Rule 10o already read these spellings for the never-bound closure,
`may_bind`, O04-B08 and the protected-formal closure. This card makes three
more readers take them as writes:

- rule 10d's unrebound formals and derived locals
  (`container_publication::CallerFormals::read`; the counted users' stable
  formals read the same set);
- rule 5l's element-only names and its `written` set
  (`list_iteration::function_facts`);
- P-ILI-BODY's cursor check (`list_iteration::body_leaves_cursors`).

Each reader now also refuses every name in
`lexical_nested_assignment::parenthesised_names`. That set is rule 10o's
`parenthesised_writes` plus each parenthesised assignment destination. So a
reader can only admit fewer names. Member release P1 needs no change: it
admits a base only as `B -> G`, a null test, or a whole actual of a releasing
or borrowing call, and refuses any other occurrence, a parenthesised write
included.

Two fixtures move from Safe to Unknown. In each, a body writes its
intrusive-list cursor as `( it ) = it->next`, plainly or through a macro. At
the base the iteration route admitted that body although its P-ILI-BODY
premise was false. The plain spelling was already Unknown, and both
parenthesised spellings now match it exactly. No existing lock or pinned
expectation moved in the targeted runs. A static census of the Fluent Bit
`da48bebb` sources finds no input whose decision can change. The follow-up is
retired.

## 1. Re-verification at base

At `892c0d37b`, `written_names` and `parenthesised_writes` are read only by
`typed_field_access::bound_names`, `borrowed_actual` and `aggregate_store`.
The readers the follow-up names do not call them:

- `legacy_container_publication.rs::writes`;
- `legacy_list_iteration.rs::function_facts` and `written_at`.

A probe at base confirmed the gap. `CallerFormals` called a formal written
only as `( q ) = …` stable. The iteration route admitted a body that writes
its cursor as `( it ) = it->next` or `REBIND(it, it->next)`: both are `Safe`
at base ([base outcomes](artifacts/base-outcomes.txt)). The entry has no
`depends_on`.

**The return-family and sub-object-store readers** named in the follow-up
have no reader of their own that finds writes by adjacency:

- The return family refuses any `=` in a return expression
  (`legacy_return_family.rs`, `is_assignment`), whatever its destination. Its
  `untracked` premise is `never_bound`, which rule 10o already fixed.
- The sub-object-store route reads only its own statement's destination and
  value, through declaration facts and the never-bound closure.

Neither needs a change.

## 2. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/lexical_nested_assignment.rs` | New `parenthesised_names`: the `parenthesised_writes` names plus every parenthesised `Assignment` destination. Unit test `parenthesised_names_are_the_group_spelled_writes_only`. |
| `crates/qcore-c-gateway/src/legacy_container_publication.rs` | `CallerFormals::read`, between `FQ-75 hook` comments. `parenthesised_names` is read on the unfused tokens. A formal it names is not stable, and a local it names is not derived. Unit test `a_parenthesised_rebinding_is_a_rebinding`. |
| `crates/qcore-c-gateway/src/legacy_list_iteration.rs` | `element_only_names` is extracted unchanged from `function_facts`, then also refuses every parenthesised name. `written` is extended with the parenthesised names. `body_leaves_cursors` refuses a cursor that is a parenthesised name. Unit tests: `a_parenthesised_cursor_write_declines_the_body`, `parenthesised_writes_are_written_and_not_element_only` (which also shows the gap with an empty set), and `parenthesised_write_readers_vectors_hold`. |
| `crates/qcore-c-gateway/tests/vectors/parenthesised_write_readers.vectors.json` (new) | Single-source decision vectors (`decision-vectors/1`). Table `write_form` has 12 rows. |
| `crates/qcore-c-gateway/tests/fq75_parenthesised_write_readers.rs` (new) | End-to-end controls (§4) and the verdict lock. |
| `crates/qcore-c-gateway/tests/locks/fq75_parenthesised_write_readers.verdicts.lock` (new) | 18 cases, written by `gateway_verdicts.py sync`. |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Never-Safe case `parenthesised-cursor-write-in-list-iteration`, and the entry point `10o` → `lexical_nested_assignment::parenthesised_names`. |
| `proof/QCore/ParenthesisedWriteReaders.lean`, `proof/AuditParenthesisedWriteReaders.lean`, `proof/QCore/Vectors/ParenthesisedWriteReadersVectors.lean` (generated), `proof/QCore.lean` (generated) | The Lean parity module, its audit and the generated vector module. |
| `docs/agents/rules/10o.md`, `docs/agents/gateway.md` (generated) | The amendment paragraph. |
| `docs/reports/fq-75-w47-parenthesised-write-readers/` | This report, the census script and its artifacts, and the amendments. |

Every change under `crates/*/src` is a behaviour change: a monotone refusal.
The one extraction, `element_only_names`, moves code out of `function_facts`
without changing what it does.

## 3. Theorems (`QCore.ParenthesisedWriteReaders`, 14, plus 1 generated vector theorem, all audited)

The model classifies one occurrence of a name by its `WriteForm`. There are
12 forms: assignment, compound assignment, step and address, each spelled
plainly or in parentheses; a member store; a comparison; and a plain or
parenthesised read. `isWrite` is C's answer, `adjacencySees` is the old
reader's answer, and `amendedSees` is their union with the group reading.

| Theorem | Statement |
|---|---|
| `the_adjacency_reading_misses_a_parenthesised_write` | `( x ) = …` writes `x`, and the adjacency reading does not see it (the gap) |
| `the_amended_reading_is_exact` | `amendedSees form = isWrite form` for every form |
| `the_adjacency_reading_sees_only_writes` | the old reading was sound where it answered |
| `the_amended_reading_keeps_every_old_write` | every write the old reading saw, the amended reading sees |
| `the_amended_reader_admits_nothing_new` | over a body, a name the amended reader calls unwritten, the old reader also called unwritten: a monotone refusal |
| `an_unwritten_name_has_no_write` | soundness: a name the amended reader calls unwritten has no writing occurrence |
| `the_amended_writes_are_the_writes` | the amended reader's writes of a name are exactly its writes in C |
| `a_derived_local_has_one_write` | rule 10d: a local with one amended write has exactly one write |
| `the_old_derived_reading_missed_a_write` | the old reading counted one write where there are two |
| `the_old_unwritten_answer_was_unsound` | on the `(var) = …` shape the old reader answers unwritten and the amended reader refuses |
| `a_read_only_name_stays_unwritten` | non-vacuity: reads, comparisons and member stores keep a name unwritten |
| `p1_refuses_a_written_base`, `p1_refuses_a_parenthesised_assignment`, `p1_admits_its_shapes` | member release P1 admits only its four shapes, so it refuses a written base in either spelling; non-vacuity |
| `write_form_vectors_hold` (generated) | the 12-row table equals `amendedSees` |

**Binding.** `tests/vectors/parenthesised_write_readers.vectors.json` is the
single source. The unit test `parenthesised_write_readers_vectors_hold` runs
three readers on one representative token body per row: `CallerFormals`
stability, `body_leaves_cursors` and `function_facts(..).written`. All three
must agree with each other and with the row.

**Premises stated, not proved (trust boundary 28):**

- that the token readers classify each occurrence as its form;
- the Rust-to-Lean correspondence.

The model takes `isWrite` as C's meaning of each form.

## 4. End-to-end controls (`fq75_parenthesised_write_readers`, 18 cases)

The prelude matches `container_root_reach.rs`: the Monkey list macros, plus
`REBIND(v, x)`, which expands to `(v) = (x)`. The base column was measured by
restoring the three base source files at `892c0d37b` with the new suite in
place. That build was temporary and is not committed. Both columns are in
[base](artifacts/base-outcomes.txt) and [tip](artifacts/tip-outcomes.txt).

| Case | Base | Tip |
|---|---|---|
| `pub_keep_01_stable_formal`, `pub_keep_03_derived_local`, `iter_keep_01_reads_elements` | Safe | Safe |
| `pub_keep_02_parenthesised_read` (`&(q)->items`, a read) | Unknown | Unknown, unchanged |
| `pub_plain_01_formal_rebound` | Unknown (publication refused, assignment) | unchanged |
| `pub_neg_01/02` (`(q) = &local`, `REBIND`), `pub_neg_03` (derived local rebound) | Unknown (`unsupported assignment expression` only) | Unknown, and the publication is now refused as in the plain case |
| `iter_plain_01_cursor_written` (`it = it->next`) | Unknown | unchanged |
| **`iter_neg_01_cursor_parenthesised`, `iter_neg_02_cursor_macro`** | **Safe** | **Unknown**, the same vector as `iter_plain_01` |
| `iter_neg_03_cursor_reallocated_macro`, `iter_neg_05_cursor_into_released_macro` | Unknown | Unknown (the iteration is now declined) |
| `iter_plain_02/03/05`, `iter_keep_02` | as tip | unchanged |
| `iter_neg_04_element_name_parenthesised` | Unsafe (provisional leak) | Unsafe, plus `unknown_alias:it` as in `iter_plain_02` |

Every `neg_*` case is pinned as never `Safe`. Each moved row is attributed to
this card: the parenthesised cursor write now declines the iteration, and the
parenthesised root rebinding now refuses the publication. Each moved row now
matches its plain-spelled twin.

## 5. Production measurement

There was no audit run, and these are the measured reasons.

- **Fluent Bit at main's pin `da48bebb`.** The script
  [`scripts/macro_census.py`](scripts/macro_census.py) was run over
  `git archive da48bebb plugins src include`
  ([artifact](artifacts/fb-da48bebb-macro-census.json)). It found no direct
  parenthesised write in any `.c` file. It found five function-like macros
  that write a parameter in parentheses:
  - `flb_json_node_arr_foreach` and `flb_json_node_obj_foreach`, used only in
    `src/opentelemetry/flb_opentelemetry_logs_json.c`. Their written arguments
    are locals declared without an initialiser, so none is a formal or a
    derived local. They are not intrusive-list cursors, and none is assigned
    `= ({`.
  - `BIT_SET` (`in_mqtt`), which is never used.
  - `FREE_AND_SET_NULL` (bundled libmaxminddb), only ever applied to member
    paths, so the group is never a sole name.
  - `va_copy`, in a libtap test header.

  Over the `lib/` headers the plugins include (monkey, cfl, cmetrics,
  ctraces, chunkio, msgpack-c), the only hits are libevent internals and
  msgpack's `*(to) = …`, whose argument is always an address expression. So no
  Fluent Bit unit at the pin reaches a changed decision. This is a static
  argument, not an audit difference.
- **The pinned corpus** (rule 10o's census: 803 parenthesised-destination
  records, 72 spellings, **0 formals**, 0 in the then system slice) was not
  re-run. Its inputs (`build/cycle19`) are not present on this host. Because
  there are 0 formals, rule 10d's stable formals and the counted users cannot
  move there. Element-only names, `written` and the cursor check can only move
  toward refusal. The integrator's landing measurement is the arbiter.

## 6. Findings

- Base soundness gap, now closed: the intrusive-list iteration route admitted
  a body that writes its cursor through a parenthesised destination
  (`iter_neg_01/02`, `Safe` at base). It is enrolled as the adversarial case
  `parenthesised-cursor-write-in-list-iteration`.
- Other token-adjacency write readers outside this follow-up's list share the
  shape:
  - `owned_out_member::writes`, a copy of `CallerFormals::writes`;
  - `legacy_callback_route::rebound`;
  - `loop_owner_coro_plugin::assigned_after`.

  They are registered as `FQ75-OTHER-ADJACENCY-WRITE-READERS`.

## 7. Files likely to conflict

- `crates/qcore-c-gateway/src/{legacy_list_iteration.rs,legacy_container_publication.rs,lexical_nested_assignment.rs}`
- `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`
- `crates/qcore-c-gateway/tests/support/rule_entry_points.rs` (an appended entry)
- `docs/agents/rules/10o.md`
- generated: `docs/agents/gateway.md`, `proof/QCore.lean`, `docs/reports/INDEX.md`

## 8. Gate

See [gate.md](gate.md), which is written after the scoped gate finishes.
