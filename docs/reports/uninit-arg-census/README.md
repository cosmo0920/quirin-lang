# UNINIT-ARG-CENSUS: what the source-review rows are made of

Card UNINIT-ARG-CENSUS, branch `card/uninit-arg-census`, base `7fce426f2`.
USER DECISION 2026-12-15: the user saw many `source review Unknown
UninitializedCallArgument` ("initialization of automatic X is unproved") and
`FixedArrayWrite` rows and asked whether they can move; "we inject both two
census and implementation cards to the current cycle". This card measures and
classifies the rows. It changes no analyser behaviour, contract, lock or pin.
The sibling implementation cards are OUT-PARAM-ON-RETURN-INIT,
OUT-PARAM-UNCONDITIONAL-WRITERS and LOG-VSNPRINTF-OVERRUN-WITNESS.

The rows come from `source_observations.rs` (`collect`). They are review
rows: the module says they are "never an input to a custody verdict", and
every row is printed `Unknown`. A row "moving" here means the must-initialize
walk stops raising it (the argument is proved initialized) or the write bound
is proved. It does not mean a function verdict moves.

## 1. Measurement

- Fluent Bit `26af7778b95dcdd148e4abe7afdddc94a7a2dcd7` (the revision the
  user's rows came from), a real git checkout made by `quirin-audit prepare
  --revision 26af7778b… --clang /usr/lib/llvm-21/bin/clang` into this
  worktree's `private/fb-26af7778b` (build lane, exit 0).
- `python3 providers/package.py checkers` first (build lane, exit 0).
- `quirin-audit` built from the base (`cargo build --release -p qcore-audit`),
  sha256 `2d30254c821bbeed…`.
- [run-routes.sh](run-routes.sh) runs the two function-linker routes back to
  back inside **one** audit slot (`gate_slot.py audit`, ticket 1428, slot
  1). The arguments are those `quirin-audit prepare --run` chains:
  `--monkey-linked --jobs 12 --function-linker <prepared>/function-fragments`,
  plus, for **core-throttle**, `--selection core-throttle-selection.json
  --library-providers core-library-providers.json` (the `--fb-core` preset),
  and for **current** no selection (`current-audit.json`'s libraries cmetrics,
  ctraces, librdkafka, chunkio, fluent_bit, plus linked Monkey).
- Wall clock: core-throttle 11:24:57 to 11:33:26 UTC, current 11:33:26 to
  12:26:29 (slot held 61.5 min). Both exits 0. Peak resident set 9.1 GiB
  against the 7 GiB admission budget (gate_slot warned; nothing was killed).
  Most of the current run was two librdkafka units (`rdkafka_admin.c`,
  `rdkafka_mock_handlers.c`), about 45 min each.

| route | units | functions | Safe / Pending / Unknown / Unsafe | UninitializedCallArgument rows | FixedArrayWrite rows | SourceReviewUnavailable |
|---|---:|---:|---|---:|---:|---:|
| core-throttle | 130 | 2,280 | 537 / 237 / 1,505 / 1 | 180 | 7 | 0 |
| current | 187 | 4,970 | 1,181 / 0 / 3,774 / 15 | 1,393 | 20 | 0 |

Console sha256: core-throttle `8340ef8472e9b8c7…`, current `11a569aa554efb41…`
(kept in `private/census/routes/`, not committed). Those are the only two
`ObservationKind`s that occur. The two routes print 1,600 rows, which are
**1,478 distinct sites**: 117 occur on both routes, 65 only on core-throttle
and 1,296 only on current. A site is (kind, source file, function, line,
message). core-throttle prints `src/flb_pack.c` twice (a second compile
`#1`), so its 180 rows are 175 sites. All counts below are distinct sites:
1,458 UninitializedCallArgument sites in 308 functions, and 20 FixedArrayWrite
sites.

## 2. Method

[census.py](census.py) reads the console lines. For each affected function it
dumps the Clang JSON AST with the unit's own compile command
(`-Xclang -ast-dump=json -ast-dump-filter=<function>`, Clang 21) and
classifies the site on the AST. It uses no regex on C source. Writes and uses
are ordered by AST pre-order, not by file offset. Every node of a macro
expansion shares one offset, and librdkafka's buffer readers expand both `&x`
and the use of `x` on one line. The script then:

- finds the use: argument *n* of the named call on the row's line, a
  `DeclRefExpr` to the variable;
- collects every write to the variable: `x = e`; `&x` as a direct call
  argument (callee, position); or another `&x`, by its parent: `*&x = e`, an
  alias `T *p = &x`, and so on;
- drops writes that sit in the other arm of an `if` or `?:` from the use;
- picks the latest remaining `&x` call write as the writer and looks for a
  test of its result that dominates the use. The test can be the call in an
  `if`, `while` or `&&` condition, or a status variable (`r = f(&x)`) tested
  before it is reassigned. The use must then be in the matching branch, after
  an exiting branch, or after a fallback assignment.

Classes:

- **A**: written through `&x` by a callee, and the use is guarded by that
  callee's result. Recorded: callee, guard text and line, and shape.
  - **A-direct**: the guard alone decides.
  - **A-correlated** (`correlated-exit`): the failure branch exits only under
    a further test.
- **B**: written through `&x` by a callee, and no test of its result
  dominates the use (the callee must write unconditionally).
- **C**: only plain assignments, under a loop, a switch arm, a branch or a
  condition.
- **D**: the remaining shapes. All 454 D sites here are `&x` that is not a
  direct call argument.

## 3. UninitializedCallArgument: classes

| class | sites | functions | core-throttle sites | current sites |
|---|---:|---:|---:|---:|
| A-direct | 269 | 112 | 150 | 218 |
| A-correlated | 588 | 90 | 0 | 588 |
| B | 97 | 43 | 21 | 84 |
| C | 50 | 24 | 3 | 50 |
| D | 454 | 122 | 1 | 453 |
| total | 1,458 | 308 | 175 | 1,393 |

(Functions are counted per class, so the column overlaps. 308 is the number
of distinct functions.)

A-direct shapes: status variable then-branch 91, status early exit 98 (and
"else exits" 2), call-in-condition early exit 40, loop condition 23, branch
then 9, else 1, fallback assignment on failure 5 (`if (f(&x) != 0) x = 0;`).

By library (all classes): librdkafka 1,263 (A 692 of which 588 correlated, B
71, C 47, D 453); Fluent Bit sources 91 (A 72, B 18, D 1); cmetrics 58;
cprofiles 19; ctraces 13; chunkio 8; Monkey 6. Of librdkafka's sites, 202 are
in its built-in unit tests (`ut_*`, `unittest_*`): D 146, B 43, A-direct 9,
C 4.

### A-correlated: librdkafka's buffer readers (588 sites, 90 functions)

All 588 sites have the writer `rd_slice_read`, reached through `rd_kafka_buf_read_*`
macros (`rd_kafka_buf_read_str` 160, `_i32` 137, and so on). `rd_kafka_buf_read`
expands to `if (!rd_slice_read(&rkbuf->rkbuf_reader, dst, len))
rd_kafka_buf_check_len(rkbuf, len);`. `check_len` jumps to `err_parse` only if
`len > rd_slice_remains(...)`. `rd_slice_read` returns 0 exactly when
`rd_slice_remains(slice) < size` (`rdbuf.c:918`). The use is therefore safe,
but only through that correlation: a relational contract on `rd_slice_read`
alone does not reach it. It is outside both sibling cards. It is registered as
UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION.

### D: stores the walk does not read (454 sites)

- `escape:store-through-*&x` (251 sites): `*(&x) = e`, where a macro parameter
  `dstptr` receives `&x` and the macro stores `*(dstptr) = …`. Examples are
  `rd_kafka_buf_read_arraycnt` and `ut_initMetadataConditionalRack(&metadata,
  …)`; 146 of these are in unit tests. The "=" arm only reads
  `decl_ref(left)`, so `*&x` is not seen as a write.
- `escape:pointer-alias-init` (202 sites): `rd_kafka_buf_read_i32(rkbuf, &x)`
  expands to `int32_t *_vp = &x; rd_kafka_buf_read(..., &_v, ...); *_vp =
  be32toh(_v);`. The write reaches `x` only through the local alias `_vp`.
  These sites also carry the A-correlated guard.
- 1 other site: `(char *)&dispatch + received` in a partial-read loop
  (`flb_engine.c:1903`).

Registered as UNINIT-ARG-STORE-THROUGH-ADDRESS and
UNINIT-ARG-LOCAL-POINTER-ALIAS.

### B: the use is not guarded by the writer's result (97 sites)

The largest writers are `setupRackAwareAssignment0` (34 sites, librdkafka unit
tests), `rd_kafka_oidc_client_credentials_build_post_fields` 9,
`flb_input_chunk_get_tag` 4 (`flb_input_chunk_destroy` ignores the result and
tests the sibling `tag_buf`; the callee writes both out-parameters on both
paths, `flb_input_chunk.c:3893-3910`), `lua_tolstring` 7 (LuaJIT writes `*len`
on every path, `lj_api.c:493-510`), `rd_kafka_curr_msgs_get` 6,
`flb_vector8_load` 5, `memcpy` 5, `cio_file_calculate_checksum` 4,
`rd_string_split` 4 and `cmt_metric_get_value_snapshot` 3. Shapes: result
never tested 75, result tested but not dominating the use 22.

### C: plain assignments only (50 sites, 24 functions)

- **Assignment in a condition or for-init (36 sites).** Examples:
  `while (a && (rkbuf = TAILQ_FIRST(...)))`, `if (x && (n = f()) >= (o = g()))`,
  `for (j = 0; ...)` with `j` read after the loop, and `RD_LIST_FOREACH`'s
  `(elem = rd_list_elem(...))` condition. Every path that reaches the use has
  run the assignment. The walk loses it: the `&&` arm joins the skipped state
  and does not restore it on the true edge, and the loop arms join the
  pre-loop state, init and condition included. Not maybe-uninitialized.
  Registered as UNINIT-ARG-CONDITION-ASSIGNMENT.
- **Correlated guard (8 sites).** In `cmt_filter.c:531,549`, the predicate
  `flags & CMT_FILTER_PREFIX` is tested again. In `rdkafka_mock_handlers.c`
  (Heartbeat, LeaveGroup), `if (!err)` is tested twice and the first block
  only sets `err`. The existing `guarded_init` reads only `x` or `p->f`
  guards that neither branch mutates. Not maybe-uninitialized.
- **Assert-only third arm (6 sites).** See the findings in section 7.

## 4. Writer table (classes A and B)

100 writers cover 954 sites. 32 of them cover a single site. 25 of the
writers have an `extern fn` declaration in some module under `providers/` or
`contract/` (found by name; whether the route loads that module is a separate
question). None of those declarations has a non-relational `resource_out`,
which is why the walk does not clear the variable. Three carry a relational
one: `ctr_mpack_consume_string_or_nil_tag`, `ctr_mpack_consume_string_tag`
and `cmt_mpack_consume_string_tag` (see finding 3). The top 30, ranked by
sites:

| writer | sites | A | B | functions | A guard (sites) | contract today |
|---|---:|---:|---:|---:|---|---|
| `rd_slice_read` | 584 | 584 | 0 | 89 | via `rd_kafka_buf_read_*` (correlated) | none |
| `setupRackAwareAssignment0` | 34 | 0 | 34 | 4 | | none (unit test) |
| `cio_chunk_get_content` | 14 | 14 | 0 | 2 | `ret != CIO_OK` → exit (10); `ret == CIO_OK` (4) | qcore-provider-chunkio `chunkio/resource_content.qv` |
| `cprof_mpack_consume_binary_tag` | 12 | 12 | 0 | 3 | `result == CPROF_MPACK_SUCCESS` | none |
| `flb_input_chunk_get_tag` | 12 | 8 | 4 | 4 | `ret == -1` → exit (6); `result == -1` (2) | quirin-provider-fluent-bit `fluent_bit/engine_blockers.qv` |
| `flb_pipe_read_all` | 12 | 12 | 0 | 1 | `ret != sizeof(struct flb_output_dispatch *) \|\| dispatch == NULL` → exit | quirin-provider-fluent-bit `fluent_bit/flb_pipe.qv` |
| `cmt_mpack_consume_uint_tag` | 10 | 10 | 0 | 10 | `result == CMT_DECODE_MSGPACK_SUCCESS` | quirin-provider-cmetrics `cmetrics/mpack_utils.qv` |
| `ctr_mpack_consume_string_or_nil_tag` | 10 | 10 | 0 | 5 | `result == CTR_MPACK_SUCCESS && value != NULL` | quirin-provider-ctraces `ctraces/mpack_string_out.qv` **relational** |
| `prom_label_iter_next` | 9 | 9 | 0 | 1 | `while (prom_label_iter_next(...))` | none |
| `rd_kafka_broker_name_parse` | 9 | 9 | 0 | 1 | `== -1` → break | none |
| `rd_kafka_consumer_group_metadata_write` | 9 | 9 | 0 | 1 | `RD_UT_ASSERT` (unit test) | none |
| `rd_kafka_oidc_client_credentials_build_post_fields` | 9 | 0 | 9 | 3 | | none |
| `cmt_exp_histogram_to_explicit` | 8 | 8 | 0 | 2 | `(...) == 0` | none |
| `lua_tolstring` | 7 | 0 | 7 | 4 | | quirin-provider-luajit `luajit/table_alloc.qv` |
| `rd_kafka_txn_curr_api_begin` | 7 | 7 | 0 | 3 | `if ((error = ...)) return error;` | none |
| `set_up_time_series_for_label_set` | 7 | 7 | 0 | 2 | `result == CMT_ENCODE_PROMETHEUS_REMOTE_WRITE_SUCCESS` | none |
| `flb_notification_receive` | 6 | 6 | 0 | 3 | `ret == 0` | none |
| `rd_http_get` | 6 | 6 | 0 | 1 | `if (unlikely(err)) …` | none |
| `rd_kafka_curr_msgs_get` | 6 | 0 | 6 | 3 | | none |
| `unpack_basic_type` | 6 | 6 | 0 | 1 | `CMT_DECODE_MSGPACK_SUCCESS == result` | none |
| `flb_mp_validate_log_chunk` | 5 | 5 | 0 | 1 | `ret == -1` (use on the failure branch: `offset` is written on failure too) | quirin-provider-fluent-bit `fluent_bit/flb_mp.qv` |
| `flb_mp_validate_metric_chunk` | 5 | 5 | 0 | 1 | as above | quirin-provider-fluent-bit `fluent_bit/flb_mp.qv` |
| `flb_vector8_load` | 5 | 0 | 5 | 2 | | quirin-provider-flb-simd `flb_simd/simd.qv` |
| `getaddrinfo` | 5 | 5 | 0 | 4 | `ret != 0` → exit | none |
| `memcpy` | 5 | 0 | 5 | 5 | | quirin-provider-libc `libc/string.qv` |
| `pb_decode_tag` | 5 | 5 | 0 | 1 | `!pb_decode_tag(...)` → exit | none |
| `rd_slice_peek` | 5 | 5 | 0 | 2 | via `rd_kafka_buf_peek_*` (correlated) | none |
| `rd_slice_reader` | 5 | 5 | 0 | 5 | `while (rd_slice_reader(...))` | none |
| `rd_string_split` | 5 | 1 | 4 | 5 | `!providers` (1) | none |
| `LZ4F_createCompressionContext` | 4 | 4 | 0 | 1 | `r` → exit | none |

The full table, with every guard relation and every contract module, is
`summary.writers` in [census.json](census.json).

What the siblings can move, read from the table. These are upper bounds: each
needs the contract or rule to hold for the callee.

- **OUT-PARAM-ON-RETURN-INIT.** The A-direct class: 269 sites in 112
  functions, 79 writers. 150 of these sites are on core-throttle.
- **OUT-PARAM-UNCONDITIONAL-WRITERS.** Class B: 97 sites, 24 writers (43 of
  the sites are librdkafka unit tests). Some A-direct writers also write on
  every path: `flb_input_chunk_get_tag`, `lua_tolstring`, and
  `flb_mp_validate_*`, which writes `offset` on failure. A non-relational
  `resource_out` on those would also clear their A sites.
- **LOG-VSNPRINTF-OVERRUN-WITNESS.** 3 FixedArrayWrite sites (section 5).
- **Not covered by any sibling.** A-correlated 588, D 454, C 50.

## 5. FixedArrayWrite (20 sites)

| why the bound fails | sites | where |
|---|---:|---|
| index is a `vsnprintf` return (`buf[ret] = '\0'` after `ret >= 0`) | 3 | `cio_log.c:48`, `cmt_log.c:52`, `ctr_log.c:49` (range-not-contained: `[0, 2^31)` against 256) |
| post-increment counter, no fact relating it to the array | 7 | `cmt_mpack_utils.c:237` (`seen[seen_count++]`), nanopb `pb_encode_varint_32` (3), `rdkafka_mock_handlers.c:4589,5067`, Monkey `mk_lib.c:645` (`tmp[i++]`, hex digits of a `size_t`) |
| loop counter with a symbolic bound | 5 | `rdkafka_ssl.c:2167`, `rdkafka_telemetry.c:216`, `rdunittest.c:175`, two sticky-assignor unit tests |
| index from a call, bounded by an argument or a guard the interval model does not read | 3 | `rdkafka_offset.c:209` (`r = fread(buf, 1, sizeof(buf) - 1, …)`), Monkey `mk_user.c:60` (`limit + offset >= user_len` → return), Monkey `mk_http_parser.c:601` (`(unsigned long) len > sizeof(tmp) - 1 \|\| len == 0` → return; the cast and the `\|\|` defeat the existing `sizeof` guard reader) |
| incremented counter in a callback loop | 1 | `ctr_mpack_utils.c:429` (`handled_entries[callback_index]`) |
| `8 + i` | 1 | `rdkafka.c:7231` (`rd_kafka_Uuid_str`) |

By refusal: `bounds-unsupported-range` 17, `bounds-range-not-contained` 3 (the
`vsnprintf` sites). The `vsnprintf` sites are LOG-VSNPRINTF-OVERRUN-WITNESS's.
The others are registered as FIXED-ARRAY-WRITE-BOUND-SHAPES.

## 6. Spot checks (by hand, against the source)

Twenty-nine UninitializedCallArgument sites and six FixedArrayWrite sites were
read by hand. All agree with the class, after the three classifier fixes
listed below.

- **A**: `flb_engine.c:1736` (`flb_pipe_read_all`, `||` early exit);
  `flb_input_chunk.c:1438` (`flb_mp_validate_log_chunk`, used on `ret ==
  -1`); `flb_input_chunk.c:655` (`flb_input_chunk_drop_task_route ==
  FLB_FALSE` → `continue`, refined later under `if (x < 0)`);
  `cmt_otlp_metadata.c:378` and `flb_scheduler.c:99` (fallback assignment on
  failure); `ctr_mpack_utils.c:424` and `ctr_decode_msgpack.c:262` (relational
  contract, see finding 3); `rdkafka_broker.c:5884`; `rdkafka_sasl_cyrus.c:577`;
  `rdkafka_txnmgr.c:2532`; and the `rd_kafka_buf_read` expansion (correlated).
- **B**: `flb_input_chunk.c:2725` and `:1188`; `flb_lua.c` (`lua_tolstring`);
  `flb_pack.c` (`flb_vector8_load`); `rdkafka_range_assignor.c:1212`.
- **C**: `cmt_filter.c:531,549`; `mk_iov.c:168` (for-init);
  `rdkafka_broker.c:2791` (`while` condition); `rdkafka_sticky_assignor.c:1303`
  (`&&` in an `if` condition); `rdkafka_mock_handlers.c:1734`;
  `rdkafka_msg.c:1245`; `rdkafka_admin.c:6472`; `rdkafka_range_assignor.c:483`;
  `rdkafka_request.c:348`.
- **D**: `rdkafka_cgrp.c:2207` (alias); `rdkafka_sticky_assignor.c:2641`
  (`*&x`); `rdkafka_admin.c:2642`.
- **FixedArrayWrite**: the three log sites, `mk_user.c:60`,
  `mk_http_parser.c:601` and `rdkafka_offset.c:209`.

The hand checks changed the classifier three times before the numbers above:

1. Order by AST pre-order: offsets put the librdkafka macro sites in D.
2. A `do { …; goto err; } while (0)` counts as an exit.
3. A write in the other arm of a branch is not on the use's path.

Remaining imprecision:

- The latest on-path `&x` call is taken as the writer. At `rdaddr.c:241` this
  names `resolve_cb` (a sibling `if` arm) where `getaddrinfo` and `resolve_cb`
  at `:193-195` are the guarded writers; it is counted as B.
- A guard is rendered as the macro's invocation text where it comes from a
  macro (`rd_kafka_buf_read_str`, `unlikely`, `RD_UT_ASSERT`).

## 7. Findings (none is a defect claim)

1. **No true maybe-uninitialized use is established.** Six C sites reach the
   use only through a `NOTREACHED` assertion arm:
   - `rdkafka_request.c:348,351`: `rktpar` is set in two of three arms; the
     third is `rd_assert(!"one of use_topic_id and use_topic_name should be
     true")`.
   - `rdkafka_msg.c:1245`: a `default: rd_kafka_assert(…, !"NOTREACHED")`.
   - `rdkafka_conf.c:5089,5099,5106`: unit test.

   `rd_assert` is `assert`, and the prepared compile database defines no
   `NDEBUG`, so in this configuration those paths abort. In an `NDEBUG` build
   the third arm of `rdkafka_request.c:348` would reach the use with `rktpar`
   unset, if the invariant failed.
2. **The `vsnprintf` log sites** (`cio_log.c`, `cmt_log.c`, `ctr_log.c`)
   index `buf[ret]` with `vsnprintf`'s would-be length, which can exceed
   the buffer size minus one. That is LOG-VSNPRINTF-OVERRUN-WITNESS's subject,
   not this card's.
3. **Relational contracts declared, rows still raised.** Three callees carry
   `resource_on_return(eq, 0, resource_out(output_buffer, …))`, and 14 sites
   remain where the use sits in the `== …_SUCCESS` branch.
   - On **core-throttle**, `ctraces/mpack_string_out.qv` and
     `resource_mpack_core.qv` are in `provider_selection.selected_modules`.
     Two sites remain there anyway: `ctr_mpack_utils.c:424,438`, a `while`
     loop inside the guarded branch of a `for` body. On paper, `call_outputs`
     and `on_edge` should clear them. The cause was not established.
   - On **current**, the contracts record has no provider selection and never
     names `mpack_string_out.qv`. The other 12 sites (`ctr_decode_msgpack.c`
     10, `cmt_mpack_utils.c:227,245`) may simply have no relational contract
     in force there.

   This matters to OUT-PARAM-ON-RETURN-INIT: a new relational contract moves
   only the routes that load it, and the core-throttle shape needs a control.
   Registered as UNINIT-ARG-RELATIONAL-CONTRACT-NOT-APPLIED.
4. **Resident set.** The function-linker `current` run peaked at 9.1 GiB
   against the audit slot's 7 GiB admission budget (gate_slot's own warning).
   It was driven by two librdkafka units extracted for about 45 minutes each.

## 8. Records

- [integration-amendments.json](integration-amendments.json) registers six
  follow-ups: UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION,
  UNINIT-ARG-STORE-THROUGH-ADDRESS, UNINIT-ARG-LOCAL-POINTER-ALIAS,
  UNINIT-ARG-CONDITION-ASSIGNMENT, UNINIT-ARG-RELATIONAL-CONTRACT-NOT-APPLIED
  and FIXED-ARRAY-WRITE-BOUND-SHAPES. It retires nothing and has no
  `status_edits`.
- Data: [census.json](census.json) holds the summary and one row per site.
  [census.py](census.py) regenerates it:

  ```sh
  python3 census.py --checkout P/fluent-bit-clang-source \
    --compile-database P/fluent-bit-clang-production/compile_commands.json \
    --compile-database P/monkey/monkey-build/compile_commands.json \
    --contracts-root <repo> --route core-throttle=<core console> \
    --route current=<current console> --out <private full rows> \
    --compact-out census.json
  ```

  The full per-row file (writes, contexts) stays in
  `private/census/census.json`.
- Files likely to conflict: docs/reports/INDEX.md (generated).
