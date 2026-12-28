# ARRAY-BOUNDS-INDEX-INVALIDATION: a known index range ends where something else may change the index

Base `b3c776287`, measured tip `4cd118817`. New gateway rule **11rd**.
Retires `RETURN-CORRELATED-WRITE-FOR-CONDITION`.

- `quirin-audit array-bounds` said `Safe` for 159 of this card's 239 functions
  that may leave their array. It now says so for none.
- The source review of `current` left no `FixedArrayWrite` on 67 of the 237 that
  write (the other two only read). It now leaves none out.
- **Fluent Bit:** `array-bounds` over `src` and `plugins` goes from 450 to 430
  `Safe`; the review's `FixedArrayWrite` rows on `1a9b0d532` go from 196 to 200: 12 new and 8 gone.
  Every moved row is below.
- On the landed tree the token auditor goes from 472 to 453 `Safe`; see
  [Fluent Bit at landing](#fluent-bit-at-landing).
- None of this is an upstream defect claim.

## Increment paragraph

The `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## The defect

Both readers dropped an index's range at a plain assignment only. In
`i = 3; p = &i; *p = 50; a[i] = 0;` the range `[3, 3]` survived the store. Each
reader finds events in its own representation, tokens or Clang's AST, and one
module, `index_invalidation.rs`, now decides for both what an event drops and
what a conversion keeps.

A range is kept across a call or a store through a pointer only for an automatic
object that is not `volatile` or atomic and whose address the function never
takes. No contract vocabulary says that a callee writes nothing, so none is used.
No name of a variable, field, function or file decides anything.

## What was tried, and what each gave

One function per case in
[`cases.c`](../../../crates/qcore-c-gateway/tests/fixtures/array_index_invalidation/cases.c)
(231 bad, 32 good) and
[`macros.c`](../../../crates/qcore-c-gateway/tests/fixtures/array_index_invalidation/macros.c)
(8 bad, 2 good). "Wrong before" counts bad functions the token auditor called
`Safe` at the base. The verdict lock holds the present answer of both readers for
each function.

| Kind | Tried | Wrong before | Wrong now | Examples wrong before |
|---|---|---|---|---|
| an event that is no assignment | 41 | 38 | 0 | store through an alias, `f(&i)`, callback, global across a call, static local, `volatile`, `_Atomic`, `asm` output, `setjmp` |
| members, unions, arrays of indexes | 19 | 17 | 0 | `p->len` across a call, `p = q`, a union's other member, a whole-object store |
| conversions and arithmetic | 36 | 18 | 0 | `char c = 300`, a signed value compared as unsigned, `uchar++`, `i * 3 / 2`, `i \| 7 & 3` |
| scopes, compound writes, weak guards | 44 | 12 | 0 | an inner `i` in a `for`, `if` or loop, `n >>= -1`, a second declarator that writes the first |
| loops, jumps and order | 69 | 51 | 0 | a write late in the body, `do`/`while`, `break` and `continue` values, `goto`, `switch` fall-through, `i++, a[i] = 0` |
| the bound changes after the test | 22 | 16 | 0 | `i < n && f(&i)`, `n = 50` after `i < n`, `(i = 50)` in a condition |
| macros that write | 8 | 7 | 0 | `BUMP(i)`, a macro in a condition |

Another thread is the `volatile`, atomic, global and address-taken cases: an
automatic object whose address is never taken is no other thread's. These forms
were already refused before and still are: an index read out of an array, a wrap
of `sizeof`, a guard joined by `||`, `else`, and `!=`.

Good functions: the token auditor proves 33 of 34, all but `ok_for_sum` (`8 + i` has no
reading, before or now). The base also missed `ok_while_step`.
The review does not prove six (`ok_counter`, `ok_goto_cleanup`, `ok_loop_break`,
`ok_loop_down`, `ok_unsigned_for`, `ok_while_step`); the base did not either, and
it also missed `ok_uchar`, `ok_for_sum`, `ok_for_inclusive` and
`ok_for_increment_access`.

## `for` conditions

The base reads a `for` condition's true edge into the body
(`prom_label_iter_for_condition`). The follow-up asked for more, and it is met:

- the increment now reads that edge too, in every pass
  (`prom_label_iter_for_increment`);
- controls that stay refused: the body rewrites the result, or rewrites it before
  the increment; the condition steps or assigns it; no call is in the condition;
  a comma discards the call;
- the `add_labels` rows of `cmt_encode_prometheus.c` (`1a9b0d532`): 9
  uninitialised-argument observations without the shipped contract, 0 with it, at
  the base and now.

## Fluent Bit, token auditor

`array-bounds --source-dir`, checkout `e7117a6d3`, read only.

| | accesses | Safe | Unknown | Unsafe |
|---|---|---|---|---|
| `src` | 208 -> 208 | 206 -> 199 | 2 -> 9 | 0 -> 0 |
| `src` and `plugins` | 472 -> 475 | 450 -> 430 | 22 -> 45 | 0 -> 0 |

The three extra accesses are subscripts in `while` conditions, which the base did
not check. Rows now `Unknown`:

| Row | Why | Class |
|---|---|---|
| `in_gpu_metrics/nvml_gpu.c` 419, 420, 423, 424, 452, 453, 456, 457, 485, 486, 489, 490 | `&info_count` is given to the callee; the base kept the initial value | unfounded before |
| `src/flb_oauth2.c` 776 (two arrays), 778 | `&digest_len` is given to an earlier call, and later calls may write it | unfounded before |
| `in_node_exporter_metrics/ne_netstat_linux.c` 481 (not checked before), 482, 488 | the base read the `while` body once, with `i` at 0 | unfounded before |
| `in_kubernetes_events/kubernetes_events.c` 261 | `memcpy` between the guard and the use of `v->via.str.size` | lost precision |
| `src/flb_http_client.c` 234 | `memcpy` between the guard and the use of a length whose address was taken | lost precision |
| `src/opentelemetry/flb_opentelemetry_logs.c` 105, 301, 401 | the array's address is given out elsewhere, and the loop calls `isdigit` | lost precision |

`in_blob/blob.c` 87 and `in_cpu/cpu.c` 110 to 113 were `Unknown` and stay so; only
the printed range changes.

## Fluent Bit, source review

`private/fb-1a9b0d532`, 1,373 units. `FixedArrayWrite` 196 -> 200,
`SourceReviewUnavailable` 470 -> 470. The 12 new rows:

| Row | Why | Class |
|---|---|---|
| zstd `zstd_v02.c` 1593, `zstd_v03.c` 1589, `zstd_v04.c` 1747, `zstd_v05.c` 1844, `zstd_v06.c` 1975, `zstd_v07.c` 1750 | `tableLog = 0` was kept across the callee that sets it | unfounded before |
| `src/flb_oauth2.c` 761 | the same, `digest_len` | unfounded before |
| zstd `huf_compress.c` 317, 331 | the guard is after the callee, but another call follows it | lost precision |
| `in_kubernetes_events/kubernetes_events.c` 263, `src/flb_http_client.c` 234 | `memcpy` after the guard | lost precision |
| `src/http_server/api/v1/trace.c` 605 | a length read through a pointer, across a call | lost precision |

The 8 rows that disappear are loops `for (i = 0; i < N; i++)` whose write is in
bounds. The increment now runs from a state in which the condition was true, so
`i++` cannot overflow and the lower bound 0 stays (Lean
`for_true_edge_holds_in_increment`): `rdkafka.c` 7231, `minilua.c` 1546,
`zstd_decompress_block.c` 1776, `src/flb_utils.c` 611 and 696,
`tests/internal/aws_util.c` 341, `tests/internal/collectd.c` 96 and 97. Each was
read. Fourteen `bad_for_*` functions are the controls: a body, a step or a
`continue` that sets the counter back, a wrap of `short` and `signed char`, a
condition with `||`, and writes in the increment itself.

The lost rows need a contract that says a callee writes only its destination
(`ARRAY-INDEX-CALLEE-WRITE-SET`).

## Older expectations changed

Two unit tests (three fixtures) in `array_bounds.rs` asserted `Safe` for shapes that are not:

- `snprintf_realpath_strchr_x509_digest_and_const_expr_precedence`: a pointer
  difference stored in an `int` may not fit, and `digest_len` was read again after
  later calls had its address. The fixtures now use `ptrdiff_t` and a copy, and
  the old forms are controls that must stay `Unknown`.
- `sha256_macro_ternary_clamp_while_fgets_and_ret_ptr_within`: `strlen` of an
  uninitialised buffer. The fixture now clears it.

## Changes, by file

| File | Change |
|---|---|
| `index_invalidation.rs` | new: the shared decision |
| `array_bounds/events.rs` | new: the token auditor's events, scopes, loops and jumps |
| `array_bounds.rs` | calls them; arithmetic follows C precedence and types; two one-pass loop helpers removed |
| `index_extent/source_observations.rs` | the review's events; the `for` increment's edge |
| `index_extent.rs` | the bounds consumer drops facts at a statement it does not read, at a second return and at a right operand's writes |
| `tests/array_index_invalidation.rs`, its fixtures, vectors and lock | new |
| `tests/out_param_on_return_writers_2.rs` and its lock | seven more `for` cases |
| `tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | the rule enrolled, with two cases of an index changed before a release. They run on the custody route, which does not use these readers, so they guard and do not measure this change |
| `docs/agents/rules/11rd.md` | new |

## Lean

No project axiom. In `QCore.ArrayRefinement`:

| Theorem | Statement |
|---|---|
| `range_survives_sound` | a kept range still holds after the event |
| `range_survives_iff_unchangeable` | a range is kept exactly where the event cannot change the object |
| `kept_range_admits_out_of_bounds` | counterexample: the old reading admits an index outside the array |
| `wrapTo_of_in_range`, `wrapTo_in_range`, `converted_sound` | a converted range holds the converted value |
| `kept_range_across_narrowing_is_out_of_bounds` | counterexample: a range kept across a narrowing |
| `unsigned_decrement_wraps`, `unsigned_increment_loses_lower_bound` | counterexamples for unsigned steps |
| `loop_invariant_sound` | a state the body keeps holds on every pass |
| `first_pass_range_is_not_invariant` | counterexample: a body read once from its entry |

In `QCore.SourceReviewForIncrementOrder`: `for_true_edge_holds_in_every_body`,
`for_true_edge_holds_in_increment`, and the counterexample
`rewritten_witness_is_no_fact`. 92 decision vectors bind the shared decision to
Rust. Not modelled: how each reader finds the events.

## Mutants

[`scripts/mutants.py`](scripts/mutants.py) makes one-edit changes to the six
steps. Of 144, 133 are caught by a named test. Eleven (`m37`, `m40`, `m42`, `m51`,
`m55`, `m73`, `m81`, `m90`, `m97`, `m107`, `m109`) survive: each removes a check behind which
another one still refuses the control aimed at it. `m97` is main's
`comparison_is_exact`: a status is now also refused through a conversion that
changes its value, so its controls stay refused without it. They stay, and the script lists them as `SECOND_CHECKS`. Logs and `summary.json` are in [mutations/](mutations/).

## Second step: main at `e1f022803`

Measured against `e1f022803` as "before". Main's eight later commits taught the
source review more ranges: a bound after a `for`, a second pass of a `do`, the
length of a formatted buffer, `x + k < n`, guards on constants, and `quant
#depends_on` facts. They changed only `source_observations.rs`; `array_bounds.rs`
is unchanged there. The features stay, and each fact now ends at the events of
rule 11rd and passes its conversions.

New controls are in
[`facts.c`](../../../crates/qcore-c-gateway/tests/fixtures/array_index_invalidation/facts.c)
and
[`redefined.c`](../../../crates/qcore-c-gateway/tests/fixtures/array_index_invalidation/redefined.c)
(145 bad, 33 good, 3 open). Main alone clears 86 of the bad ones; now none is.

| Fact | Bad | Cleared by main | Examples cleared by main | Now |
|---|---|---|---|---|
| bound after a `for` | 18 | 13 | counter written through an alias, by a call, in the condition; global, static, `volatile`; `goto` into the body; a `signed char` that wraps | no part but the increment may change the counter, and the bound is converted to its type |
| second pass of a `do` | 14 | 7 | the same, and `while ((i += 5) < 100)` | the true edge of the condition is the back edge |
| length of a buffer | 27 | 16 | a store through an alias, `b[n]++`, `*strchr(b, 0) = 'x'`, `%hhn`, `a[strlen(b)] = snprintf(b, ...)` | a store into the buffer ends it; an event ends it if a pointer to the buffer is handed out |
| `x + k < n` | 14 | 4 | `(signed char)(i + 1) < 10`, `volatile` | signed types only, read through value-keeping conversions |
| constants, masks, flags | 20 | 13 | `(signed char)n > 0` taken for `n > 0`; an unsigned comparison of a `-1` status; a flag of unknown value taken for unreachable | a conversion that changes what a guard reads refuses it |
| declared results, pointer pairs | 20 | 11 | the base moved in a loop, `&h` given out, a difference stored in `signed char` | events and loop writes end a pair |
| `depends_on` at entry | 26 | 18 | the caller moves the base or the result after the producer; a call from a table or through a pointer; the producer only on one path | every reference to the consumer must be a direct call that meets the clause |
| a name the unit defines | 6 | 4 | `small`, `snprintf`, `find` defined in the unit | neither the library's meaning nor a return range applies |

A pointer or parameter given to `snprintf` gave no length before and gives none
now. `ok_loop_break` of the first step is now proved, by the bound after a `for`:
its lock row and its name in the list of unproved cases are the only change to
the first step's expectations. No test of main was changed.

### Open: three clearances without a foundation

They are kept because main's tests or records expect them. Each needs a decision.

1. `quant_depends_on_discharges_verified_static_callers_and_refuses_violations`,
   `copy_prefix_in_bounds`: `int len = (int)(zone - base); if (len < 46)
   addr_buf[len] = 0;`. `zone - base >= 0` holds in `ptrdiff_t`, but above
   `INT_MAX` the `int` is negative (Lean `nonneg_difference_narrows_to_negative`).
   Only this shape, a known difference converted directly to `int`, is kept;
   through a variable it is refused. Controls `open_find_in_int`,
   `open_dep_in_int`.
2. The same test, `parse_subseconds_ok`: the clause says `nonneg(#len)` when
   `flb_strptime` returned non-null, and `caller_ok` passes its own unchecked
   `s_len`. With `s_len = -100` the body writes `buf[-98]`. The clause relates
   nothing to `len`, so no check of the call can establish it. The shipped
   contract of `parse_subseconds` has the same form.
3. An `initialized(#out)` clause of a function whose body is in the unit is not
   checked against that body (`open_redefined_initialized`).

### Fluent Bit

`array-bounds`: the numbers and rows of the first step, unchanged (`src` 206 ->
199 `Safe`, `src` and `plugins` 450 -> 430).

`FixedArrayWrite` on `private/fb-1a9b0d532`, 1,373 units, with the 164 loadable
provider contracts: 178 -> 190. Without contracts: 179 -> 191. The new rows are the 12 of the first step's table, same lines and
classes. None disappears: main alone already proves the 8 loops of the first
step. `SourceReviewUnavailable` 470 -> 470. `UninitializedCallArgument`
2,875 -> 2,875 with contracts and 3,227 -> 3,227 without; no row moves.

### Lean

`QCore.ArrayRefinement`: `post_loop_bound_sound`, `compared_sum_sound`,
`terminated_length_bounded`, and the counterexamples
`post_loop_bound_needs_an_unwritten_counter`, `compared_wrapped_sum_is_no_bound`,
`store_ends_the_length`, `nonneg_difference_narrows_to_negative`. The second pass
of a `do` is `loop_invariant_sound`. `QCore.CrossFunctionDependsOn` had no audit
file; it has one now, and `moved_base_breaks_in_bounds`. No vector changed.

### Amendments

[integration-amendments-2.json](integration-amendments-2.json) holds only what
this step adds. The first file is already applied.

## Third step: `integrate/six-resumed` (main `5a097ae38` and six cards)

Measured against `7fcbf336f` as "before". Main's new commits taught both readers
more facts. They stay; each now ends at the events of rule 11rd and passes the
conversions of its types. New controls, all in
[`derived.c`](../../../crates/qcore-c-gateway/tests/fixtures/array_index_invalidation/derived.c)
(204 bad, 32 good): most facts are crossed with a call, a pointer store, a loop, a
`goto` in both directions, a `case`, a second return, assembly, a static, an
atomic, a `volatile` and an address given out.

Of the 204, the base alone clears 94 in the token auditor and 98 in the source
review. Now neither clears one, and the source review clears all 32 good ones.

| Fact | Bad | Cleared by the base: tokens / review | Now |
|---|---|---|---|
| `>>` of a known value | 21 | 13 / 9 | operator order of C; the value's own events and conversions |
| `!=` at an end of a range | 15 | 0 / 9 | only the exact end value trims |
| `x + k < n` with a variable `k` | 15 | 0 / 9 | `k` must have one known value |
| `ret_range` of a call | 15 | 14 / 11 | the stored result is an ordinary range; a function the unit defines has no library contract |
| `out_range` of `&x` | 16 | 13 / 11 | given after the call's own events, for an uncast, non-`volatile` `x` used once in the call |
| literals a static function returns, `const` locals | 15 | 14 / 11 | as above; a `const` local ends at a label its initializer may not reach |
| passes of a division loop | 24 | 23 / 10 | source and counter must survive the body; the bound must fit the counter's type |
| member paths | 15 | 14 / 0 | the member's own type converts; a bit-field holds no range |
| flags, value sets and guarded initialization | 58 | not read / 27 | a statement about a flag ends when the flag may change; literals are read as stored |
| precedence, conversions, writes in a condition | 9 | 3 / 1 | read in the order of C, through the types |

The write summaries of static functions had the same gap: a result or a constant
written through a parameter outlived a second store, a step or a loop. They also
counted `*(char *) out = 1` as a write of the whole object of the caller. A write
now counts only under the parameter's own type, also where the parameter is handed
on to another function.

`refuted_writes` of this card and `violation` of main were one idea. One table,
`write_verdicts`, now holds a verdict per write; two states that disagree give
`Unknown`. A write that the walk refutes and the bounds consumer clears, or the
reverse, is published as `Unknown`, never as `Safe`.

### Where the two sides disagree

The answer that is not `Safe` is taken:

- `f1_const_local_offset_early_exit_and_fail_closed_lower_bound` (a unit test of
  main) expected a write clear whose guard read `u->len` before a call and again
  after it. The callee may change `u->len`. The old form must now be reported; a
  new form that copies the length first must be clear.
- `s1_sites9_and_11_bounds_contracts_out_range_and_ret_range_with_controls` (main)
  expected `user[limit]` clear after `limit = (int)(uri->len - offset)`. `len` is a
  `size_t`: above `INT_MAX + 2` the `int` is negative and the write lies before the
  array. The old form is now the control `s1_mk_user_length_wraps_unknown`; the form
  with a bounded copy of the length must be clear. The source it was taken from has
  no such bound, so a Fluent Bit row is expected to return. That is a refusal, not
  a claim of a defect upstream.
- `quant #bounds` contracts of a name that the unit itself defines are not read by
  `array-bounds`. The source review already refused them.
- `bad_member_plain_store` (`p->n = 50; a[p->n]` with `a[10]`) moves from `Unknown`
  to `Unsafe`: main reads the stored constant, and the access is out of bounds.

No other pinned verdict of the base moves. No Fluent Bit audit was run in this
step, so the counts of the second step do not describe this tree.

## Fourth step: `integrate/six-resumed` rebased on main `9ba19c17b`

Measured against `fe51468a5` as "before". The card's work is carried over as new
commits on that tip instead of a second merge, so the six cards appear once in
the history. The numbers of the third step were measured on the old tip
`7fcbf336f`.

New controls, all in
[`elements.c`](../../../crates/qcore-c-gateway/tests/fixtures/array_index_invalidation/elements.c)
(385 bad, 41 good), under the contracts of `elements.qv`. The base clears 107 of
the bad ones in the token auditor and 18 in the source review. Now neither clears
one, and each reader keeps the good ones it can read.

| Fact of main | Bad | Cleared by the base: tokens / review | Now |
|---|---|---|---|
| a bound of `*p` and `a[i]` | 207 | 76 / 1 | ends at every call and at every store but one into an array of the function that is never handed out |
| the pointer and the index of such a path | 33 | 6 / 0 | a write, a new declaration, `volatile` or a macro that names something ends it |
| the range of an element's type | 23 | 5 / 0 | belongs to the declaration in scope; a cast declares nothing; conversions apply |
| `&`, `>>`, `%` by a variable | 32 | 12 / 0 | the variable is an ordinary index; `min(v, mask)` needs a nonnegative `v` |
| `quant #via` bounds | 13 | 8 / 0 | the same table as `quant #bounds`, so the same rules; not for a function the unit defines |
| the least value a body returns | 29 | not read / 14 | only the body's own counters, in a type an increment leaves nonnegative, converted to the return type |
| a call status kept under a guard | 44 | not read / 3 | ends with the status, with the guard, at assembly and at a label |
| a status compared as unsigned | 4 | not read / 0 | already right in the base (`comparison_is_exact`); the controls pin it |

`check_block_scaled_write`, `ModularIndexRefinement` and
`base64_decoded_len_exact` are library functions that no reader calls, so they
have nothing to end.

An element's bound now holds for both operands of `d[i] = t[s[i]]`, because the
store comes last (C11 §6.5.16p3). The first form of this change dropped it
before the read.

Kept from main as they are: `comparison_is_exact` in the source review and
`ZeroLine` in the custody classifier.

Two helpers of main were removed, because the card already had the same test:
`has_top_level_binary_or_ternary_op` (`events::is_unary_expression`) and the
one-pass loop arms (`events::walk_loop`).

### Pinned expectations

No test of main changed in this step. Of the card's own locks one message moves:
`bad_volatile_guard` stays `Unknown`, and its range now shows the unsigned type of
the element, `[0, +inf)`.

### Lean

`QCore.ArrayRefinement`: `store_ends_an_element_bound`, `masked_le_both`,
`narrow_counter_turns_negative`.

## Fifth step: `integrate/six-resumed` on main `ee26be8fd`

Measured against `340f07768` as "before". The base was rebased once more, and main
`6c81e08ba` had added three facts to the token auditor. The source review has none
of them. New controls:
[`prefixes.c`](../../../crates/qcore-c-gateway/tests/fixtures/array_index_invalidation/prefixes.c)
(168 bad, 31 good), under the contracts of `prefixes.qv`.

| Fact of main | Bad | Cleared by the base | Now 0, because |
|---|---|---|---|
| a prefix one loop validates and the next reads | 122 | 71 | it is a bound on elements: any store through a pointer, call, assembly or label ends it, and neither loop may hold one |
| a truth value is 0 or 1 | 27 | 14 | only as the loosest operator; the variable it is stored in is an ordinary index |
| a position in a string, now also under `_Generic` or a cast | 14 | 8 | it speaks of two pointers and ends with either |
| a string's length, likewise | 5 | 0 | only a cast to a pointer type is looked through |

Some of the 93 are no matter of events. Main's matcher took `for (i = 5, n = 0; ...)`
as a start at zero, a body that steps the counter twice, and a test behind an
`else`; and it read `!x + 5` and `x | y == 3` as 0 or 1. The matcher is rewritten in
`array_bounds/events/validated_prefix.rs`, which gives no fact for a statement it
does not read, and `events::is_truth_value` replaces `is_top_level_c_bool_expr`.

Four of the position cases were a gap of this card, not of main's change: a
position outlived a write of its **base** (`z = strchr(h, c); h = o; z - h`), an event
on it, and a `volatile` base. All relations of two names now end with either.

### Pinned expectations

- `generic_strchr_bool_index_and_two_pass_base64_...`, function
  `ok_generic_strchr_addr_buf`: its `int len = zone_id - out_host` is negative for
  an offset above `INT_MAX`, passes `len < 46`, and indexes before the array. The
  proved form now has `ptrdiff_t len`; the `int` form is kept and must be `Unknown`.
  The card moved main's two older tests of the same shape the same way before.

### Fluent Bit, by reading only

No audit was run on this tree. Two rows main's change was written for are expected
to be `Unknown` with the rule:

- `flb_base64_decode` (`src/flb_base64.c:219`): the second loop stores through `p`,
  and nothing says that `dst` and `src` do not overlap. Only a contract could.
- `src/flb_http_client.c:864`: `len` is an `int`, as above.

### Lean

`QCore.ArrayRefinement`: `store_ends_a_validated_prefix`,
`stepped_over_element_is_not_validated`, `negated_operand_sum_is_out_of_bounds`.
The audit now also covers main's `c_bool_index_in_bounds` and
`two_pass_validated_prefix_in_bounds`.

## Sixth step: main `92397f23b`

Measured against `92397f23b` as "before". Main had given the source review five new
ways to keep a guard on a member (`if (ins->flags) v = 1; f(); if (ins->flags)
use(v);`) and with it `v`'s initialization. No range is involved, so the token auditor
has none of them. Controls: 125 functions (101 bad, 24 good) in the unit test
`guards_kept_across_fresh_objects_and_loops_end_at_every_event`.

| Fact of main | Bad | Cleared by the base | Now 0, because |
|---|---|---|---|
| an object a `resource_return_owned` callee made is apart from a parameter's | 38 | 22 | only while the body never assigns the parameter, and until the pointer is reassigned or exposed, control may enter from elsewhere, or a store, an uncontracted call or a contract that keeps, stores or publishes an argument may link the objects (a helper that stores no pointer does not); not for a counted reference (`resource_return_kind(reference)`), nor for a function the unit defines |
| a loop keeps a guard across named writes and preserving calls | 26 | 2 | a named write keeps in a loop what it keeps outside one: a local structure a local pointer may reach does not |
| a helper of the unit writes only through its parameters | 22 | 11 | a parameter it reassigns, a cast, a local pointer and what it hands to a call may each point anywhere, so their type must differ from the guarded object's (C11 §6.5p7) |
| a call with arguments behind the declared ones (`resource_variadic_borrowed_tail`) | 4 | 1 | already right but for a reassigned parameter: each such argument is held to the same test |
| `snprintf` with a literal format without `%n` only reads its arguments | 11 | 0 | already right; a unit's own `snprintf` is now not read so |

The false `Safe` the coordinator named is the first row: `ins = p;` with `p` fresh,
then `touch(p)`. The parameter may also get the object through a slot, a global or an
earlier loop. All use the card's test that a parameter the body assigns is none.

The three tests main added keep passing unchanged. They are sound.

Boundary: a contract bounds what the callee does with its arguments, not with what
those point to. That is main's reading (`FieldInvarianceAcrossCall`), kept as it is.

### Fluent Bit

No full audit was run. The source review of 36 files of `src` at `1a9b0d532` (among
them `flb_help.c`, `flb_storage.c`, input, output, filter and engine), with contracts, against `b18bcca3a`:
`UninitializedCallArgument` stays at 5, the same rows, so the rows main's four facts were
written for (`flb_help_output`, `flb_storage_quarantine_chunk`) stay cleared.
`FixedArrayWrite` goes from 0 to 2: `flb_http_client.c:234` and `flb_oauth2.c:761`, both in
the table of [the source review](#fluent-bit-source-review).

### Time of the token auditor

The cause is the loop walk, not the events: `events::walk_loop` passed over a body at
least five times, and each pass walks the inner loops again, so the time grew about
seven times for each level of nesting. Straight-line code costs what it did. Release
builds, one file with 20 equal functions:

| Loops nested | 0 | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|---|
| before the card | 1 ms | 1 ms | 1 ms | 1 ms | 1 ms | 1 ms |
| fifth step | 2 ms | 15 ms | 79 ms | 618 ms | 4.6 s | 41.8 s |
| now | 2 ms | 11 ms | 44 ms | 229 ms | 1.2 s | 6.6 s |

Two of the passes started from the facts the pass before had started from; they are now
left out. On the 657 files of `src` and `plugins` the time falls from 9.2 s to 4.9 s
(1.0 s before the card), `flb_utils.c` from 141 to 56 ms (7 ms), and the
reports are the same byte for byte, with the bounds contracts of the 13 providers and without any. The rest is `ARRAY-BOUNDS-AUDIT-TIME`.

### Lean

`QCore.FieldInvarianceAcrossCall`: `store_to_fresh_keeps_entry_object`,
`store_to_fresh_reaches_reassigned_parameter`, `writes_to_arguments_keep_other_object`,
`reassigned_callee_parameter_reaches_other_object`.

## At landing: locals whose address a loop hands out

Main `a94e4668f` keeps a guard when a call in a loop is given the address of a
local whose type cannot hold the guarded structure. A typedef of an unnamed
structure or union prints as its own name, so it passed as a scalar and
`wipe(&z)` with `b = &z.in` kept the guard on `b->flags`. Only pointers, the
arithmetic types and named enumerations now pass without a structure to compare
(`is_builtin_scalar_type`). Sixteen controls, 11 bad and 5 good, are in
`a_local_that_may_hold_the_guarded_struct_ends_the_guard_in_a_loop`. Main's own
test is unchanged and passes.

## Fluent Bit at landing

Token auditor, `array-bounds --source-dir`, checkout `e7117a6d3`, read only, debug
builds. "Before" is the batch of cards 1, 7, 9 and 12 (`5213a9a53`), "after" is this
card on top of it (`a695de110`). The source review was not measured again, so its
counts above describe the second step only.

| | accesses | Safe | Unknown | Unsafe | time |
|---|---|---|---|---|---|
| `src` | 229 -> 234 | 226 -> 220 | 3 -> 14 | 0 -> 0 | 1.6 s -> 23.0 s |
| `src` and `plugins` | 495 -> 503 | 472 -> 453 | 23 -> 50 | 0 -> 0 | 4.1 s -> 60.0 s |

27 rows are newly `Unknown` and none leaves `Unknown`. 23 are the rows of the second
step's table. The other four:

| Row | Why |
|---|---|
| `src/flb_base64.c` 224, 225 (`flb_base64_decode`) | the second loop stores through `p`, and nothing says that `dst` and `src` do not overlap |
| `src/flb_pack.c` 1227, two accesses (`flb_pack_double_to_text`) | newly unproved; the cause was not examined |

`src/flb_http_client.c` 867, expected above to be `Unknown`, is not among the counted
accesses: `--source-dir` does not know the value of `INET6_ADDRSTRLEN`. With 46 written in its
place the row is `Safe` before and `Unknown` after.

The time is `ARRAY-BOUNDS-AUDIT-TIME`. A file of `src` alone takes between 2.7 and 19
times as long (the twelve largest); the sixth step names the cause and halves the time.
The counts were taken before it, and it changes no row.

## What stays open

| Follow-up | Reason |
|---|---|
| `ARRAY-BOUNDS-UNSEEN-PREPROCESSING` | soundness: `--source-dir` reads raw text, so both arms of an `#if` run in order, and a header's macros and `volatile` members are not seen |
| `ARRAY-ACCESS-SHAPES-NOT-INVENTORIED` | coverage: neither reader reports `*(a + i)`, `p[i]` for a pointer, or `a[0][i]`; the review also omits `a[i][0]`, `a[i]++` and `a[i] += 1` |
| `SOURCE-REVIEW-NESTED-CASE-INITIALIZATION` | soundness, found here: a `case` label inside an `if` of the `switch` body is not joined, so an uninitialised argument is missed |
| `ARRAY-INDEX-CALLEE-WRITE-SET` | precision: no contract says a callee writes only its destination |
| `DEPENDS-ON-UNFOUNDED-CLEARANCES` | soundness: the three open points of the second step |
| `ARRAY-BOUNDS-AUDIT-TIME` | speed: each level of loop nesting costs the token auditor about five times the time; Fluent Bit takes about 5 times as long as before the card |
| `ARRAY-INDEX-RANGE-PRECISION` | precision: counters and unsigned `for` in the review; an address given out elsewhere in the function; a label with a jump behind it; a validated prefix across a store to memory that does not overlap it |

## Files likely to conflict

`array_bounds.rs` (the largest edit, and one that `main` changes often: the
statement walker, `narrow_*`, the expression evaluator and the loop arms),
`index_extent/source_observations.rs`, `index_extent.rs`,
`proof/QCore/ArrayRefinement.lean`; generated: `docs/agents/gateway.md`,
`docs/agents/README.md`, `proof/QCore.lean`, `docs/reports/INDEX.md`.

## Gate

See [gate.md](gate.md).
