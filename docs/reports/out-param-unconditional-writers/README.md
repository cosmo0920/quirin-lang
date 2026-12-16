# OUT-PARAM-UNCONDITIONAL-WRITERS: plain unconditional out-parameter writes

Card OUT-PARAM-UNCONDITIONAL-WRITERS, base `7fce426f2`. User decision
2026-12-15: "Yup, we inject both two census and implementation cards to the
current cycle. launch them." The decision answered the user's question
whether the many `UninitializedCallArgument` Unknown rows ("initialization
of automatic X is unproved") can move. Sibling cards: UNINIT-ARG-CENSUS
ranks the writers; OUT-PARAM-ON-RETURN-INIT handles writers that write only
for some return values.

## Increment paragraph

**OUT-PARAM-UNCONDITIONAL-WRITERS** adds plain unconditional out-parameter
writes to the source review's initialization check (Lean
`QCore.SourceReviewObservations`).

`resource_out` establishes fresh custody through a `ptr<mut, ptr<mut, u8>>`
slot. It therefore cannot state that `lua_tolstring` stores a length through
a `size_t *`.

The new clause is `ensures normal resource_written(p);` (contract spec C04.2,
grammar `written_predicate`). It states that on every normal return the
callee stores a complete plain value through `p` whenever `p` is non-null.
`p` must be a borrowed, unkinded `ptr<mut, ...>` parameter. No custody moves,
and `custody_projection` drops the clause. The loader refuses it:

- beside a return-code class, `resource_no_return` or `resource_non_local_exit`;
- on a non-borrowed, kinded or non-`ptr<mut, ...>` position;
- when it is stated twice for one parameter.

Its only consumer is `index_extent/source_observations.rs`. A call there
initializes `NAME` when all of these hold:

- the call is direct;
- the callee's declaration (in the function map, or in the retaining table
  beside `resource_out_derived`) is plain and has matching arity;
- the declaration marks the position written;
- the actual is the uncast `&NAME`.

The declarations below cite every return path at Fluent Bit 26af7778b:

- `lua_tolstring(len)` and `luaL_checklstring(l)` in quirin-provider-luajit;
- both slots of `flb_input_chunk_get_tag`, and both out-parameters of
  `flb_mp_validate_{log,metric,trace}_chunk`, in quirin-provider-fluent-bit;
- `flb_vector8_load(v)` in quirin-provider-flb-simd.

All seven are re-pinned at 26af7778b. The last two were added after the
UNINIT-ARG-CENSUS ranking (branch tip `1dc0278f3`).

The Lean module gains six audited theorems and two vector theorems.
`writtenDischarges` has 32 `decision-vectors/1` rows, bound to Rust's
`written_discharges`.

The new locked suite `out_param_written` has 4 Safe positive rows and 7
Unknown controls. The suite also reads every row with the clause removed; each
positive row is then Unknown.

Measurement ran at unit level on the function-linker route, base `7fce426f2`
against the tip. It covered the 18 Fluent Bit 26af7778b units that pass an
address to these writers, from a real git checkout prepared by
`quirin-audit prepare`.

- Source-review rows fell from 139 to 62.
- All 77 removed rows are `UninitializedCallArgument` rows on a local these
  writers initialize. They include the 7 `len` rows of `src/flb_lua.c`.
- Against the census, 16 of its 97 class-B sites cleared (`lua_tolstring` 7,
  `flb_input_chunk_get_tag` 4, `flb_vector8_load` 5). 21 class-A sites also
  cleared (`flb_input_chunk_get_tag` 8, `flb_mp_validate_*` 13 of 14).
- No row was added, and no custody verdict or diagnostic moved.
- 30 functions are left with no source-review row. Each keeps an Unknown (26)
  or Pending (4) custody leaf, so no function or unit verdict moved:
  251 / 28 / 602 / 1 on both sides.

## 1. Why the existing vocabulary did not fit

`source_observations.rs` removed a local from its must-initialize set at
`&x` only for a non-relational `resource_out` position. `resource_out(p, n)`
means "establishes a fresh tracked resource identity written through `p`". It
requires `ptr<mut, ptr<mut, u8>>`, except for in-place kinds and descriptor
cells.

`lua_tolstring`'s `len` is a `size_t *`. Declaring it `resource_out` would
not load. If it did load, it would claim custody that the caller would then
have to release.

`resource_out_derived` does not fit either. It does not mean "written on
every return": `flb_hash_table_get` writes its derived slot only on a hit.

So the vocabulary was genuinely missing. The card adds the smallest clause
that states the fact, read by exactly one consumer.

## 2. Writers declared (Fluent Bit 26af7778b)

| Writer | Position | Every return path |
|---|---|---|
| `lua_tolstring` (`lib/luajit-c6ffc141/src/lj_api.c:493-510`) | `len` | The non-string, non-number arm runs `if (len != NULL) *len = 0;` then `return NULL;` (505-506). The string and number arms reach `if (len != NULL) *len = s->len;` then `return strdata(s);` (508-509). `lj_gc_check` and `lj_strfmt_number` may raise, but a raise does not return. |
| same, host build `host/minilua.c:5481-5493` (a pinned site) | `len` | Lua 5.1 form: `*len=0; return NULL;` when `luaV_tostring` fails, otherwise `*len=tsvalue(o)->len; return svalue(o);`. |
| `luaL_checklstring` (`lj_api.c:512-528`) | `l` | The only arm that leaves `s` unset raises (`lj_err_argt`, 524). Every normal return passes `if (len != NULL) *len = s->len;` (526) before `return strdata(s);` (527). |
| same, `host/minilua.c:5952-5956` | `l` | `lua_tolstring(L,narg,len)` writes `*len` (above); `tag_error` raises. |
| `flb_input_chunk_get_tag` (`src/flb_input_chunk.c:3893-3910`, byte-identical at 046accf6 `:3956-3973`) | `tag_buf`, `tag_len` | `return -1` after `*tag_len = -1; *tag_buf = NULL;` (3901-3903). `return 0` after `*tag_buf = view.tag; *tag_len = view.tag_length;` (3906-3909). Neither write is guarded. |
| `flb_mp_validate_metric_chunk` (`src/flb_mp.c:1388-1430`) | `out_series`, `processed_bytes` | `return 0` (1422) after both stores (1420-1421). Every other path reaches `error:` (1425), which stores both (1426-1427) before `return -1` (1429). |
| `flb_mp_validate_trace_chunk` (`src/flb_mp.c:1432-1457`) | `out_contexts`, `processed_bytes` | Both are stored at entry (1442-1443), before the loop's `return -1` (1448) and the final `return 0` (1456). |
| `flb_mp_validate_log_chunk` (`src/flb_mp.c:1459-1565`) | `out_records`, `processed_bytes` | `return 0` at 1505 after 1503-1504, and at 1557 after 1555-1556. `error:` (1559) stores both (1561-1562) before `return -1` (1564). |
| `flb_vector8_load` (`include/fluent-bit/flb_simd.h:166-177`, a `static inline` function in every including unit) | `v` | Every configuration stores the whole vector and returns: SSE2 `*v = _mm_loadu_si128(...)` (169), NEON `*v = vld1q_u8(s)` (171), RVV `*v = __riscv_vle8_v_u8m1(...)` (173), otherwise `memset(v, 0, sizeof(flb_vector8))` (175). |

`lj_api.c` and `host/minilua.c` are identical at 1a9b0d532 and 26af7778b
(`git diff --stat` is empty).

The card did not declare these:

- `luaL_optlstring` has no address-passing call in the tree.
- Writers that store only on success belong to OUT-PARAM-ON-RETURN-INIT.
- `memcpy` (5 census B sites) is not declared. It writes `n` bytes, which
  need not cover the whole destination object.
- The census's other B writers are not declared: librdkafka unit-test writers
  (`setupRackAwareAssignment0`, `rd_kafka_oidc_client_credentials_build_post_fields`),
  `rd_kafka_curr_msgs_get`, `rd_string_split` and `cio_file_calculate_checksum`.
  Their paths were not reviewed here, so they are left to
  `OUT-PARAM-UNCONDITIONAL-WRITERS-REMAINDER`.

## 3. What changed, file by file

**Under `crates/*/src`: an analyser change, not a behaviour-preserving
extraction.** It adds a clause and one consumer. Every existing clause reads
as before, and every contract without the clause serializes byte for byte as
before.

- `crates/qcore-schemas/src/contract.rs`. Adds `ResourceFunctionContract.written`
  (`BTreeSet<usize>`). Serde skips it when it is empty, and `Debug` prints it
  only when it is non-empty. `custody_projection` clears it. Adds
  `writes_on_every_return(i)`.
- `crates/qcore-contract/src/contract_loader.rs`. Parses
  `resource_written(p)`, refuses a duplicate, and validates the clause once
  every mode is read. It must be a plain declaration that returns, and the
  position must be `Borrowed`, heap-kinded (unkinded) and `ptr<mut, ...>`. The
  module doc lists the clause.
- `crates/qcore-c-gateway/src/index_extent/source_observations.rs`. The
  `resource_out` path is unchanged and still reads the function map only. A
  second path adds `written_discharges(direct, plain, arity, declared_written,
  uncast)` and `uncast_address`. That path reads the function map, or else the
  retaining table, where `resource_out_derived` declarations live, skipping a
  retaining declaration whose references its unit withdrew. There is also a
  unit test binding the vectors.
- `crates/qcore-c-gateway/tests/out_param_written.rs`,
  `tests/locks/out_param_written.verdicts.lock` (new suite, 11 cases).
- `crates/qcore-c-gateway/tests/vectors/source_review_written.vectors.json`
  (32 rows). Generated from it: `proof/QCore/Vectors/SourceReviewObservationsVectors.lean`
  and the `proof/QCore.lean` import line.
- `proof/QCore/SourceReviewObservations.lean`,
  `proof/AuditSourceReviewObservations.lean`.
- `providers/quirin-provider-luajit/contracts/luajit/table_alloc.qv`
  (`lua_tolstring`) and `contracts/luajit/error.qv` (`luaL_checklstring`). Each
  carries the cited paths in a comment. Also `src/check.rs` (the audited
  `ensures` of both) and `contracts.lock`: both entries are re-pinned at
  26af7778b, and their 1a9b0d532 identities are voided by the text change.
- `providers/quirin-provider-fluent-bit/contracts/fluent_bit/engine_blockers.qv`
  (`flb_input_chunk_get_tag`, both slots) and `contracts/fluent_bit/flb_mp.qv`
  (`flb_mp_validate_{metric,trace,log}_chunk`, both out-parameters each).
  `contracts.lock` re-pins the four at 26af7778b with the same body hashes,
  and `contract-inventory.lock` gains 8 clauses.
- `providers/quirin-provider-flb-simd/contracts/flb_simd/simd.qv`
  (`flb_vector8_load`). Also `src/check.rs` (the audited `ensures`),
  `contracts.lock` (re-pinned at 26af7778b) and `quirin-provider-settings.json`
  (the module's published SHA-256, from `contracts.py sync`).
- `docs/QCORE_CONTRACT_SPEC_r0_3.md` (C04.2 paragraph) and
  `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` (`written_predicate` and its
  placement rule).

## 4. Theorems (`QCore.SourceReviewObservations`)

| Theorem | Statement |
|---|---|
| `written_discharge_needs_every_fact` | `writtenDischarges d p a w u = true` implies all five facts hold. |
| `indirect_callee_keeps_missing` | Without a directly named callee, a missing initialization stays missing. |
| `cast_address_keeps_missing` | With a cast address actual, a missing initialization stays missing. |
| `undeclared_position_keeps_missing` | When the position is not declared written, a missing initialization stays missing. |
| `relational_declaration_keeps_missing` | When the declaration has return-code classes, a missing initialization stays missing. |
| `a_declared_uncast_write_discharges` | With every fact, the local is initialized. |
| `source_review_written_vectors_hold`, `..._count` (generated) | The 32 rows agree with `writtenDischarges`. |

Rust binding: `written_decision_vectors_hold` evaluates `written_discharges`
on the same 32 rows. Whether a declaration is true of the callee's body is a
premise of the reading, not something the module proves. It is the reviewed
contract, held by the pin and registered as `OUT-PARAM-WRITTEN-BODY-CHECK`.

## 5. Controls (`tests/out_param_written.rs`, locked)

A row reads Safe only when the linked custody leaf is Safe and no source
observation remains.

The suite runs every row twice, under the declarations and under the same
declarations with each `resource_written` line removed. The second run is the
base reading; at the base the loader does not know the clause.

| Row | Tip | Without the clause |
|---|---|---|
| `written_len` (`w_tolstring(L, 1, &len)`, then use) | Safe | Unknown (`len`) |
| `written_two_slots` (`w_get_tag(ic, &tag, &tag_len)`, a retaining declaration beside `resource_out_derived`) | Safe | Unknown (`tag`, `tag_len`) |
| `written_parenthesized` (`(&len)`) | Safe | Unknown |
| `written_on_both_branches` | Safe | Unknown |
| `no_writer_call` | Unknown | Unknown |
| `borrowed_only` (a borrow-only callee) | Unknown | Unknown |
| `cast_callee` (`((w_reader) w_tolstring)(...)`) | Unknown | Unknown |
| `indirect_callee` (through a function-pointer formal) | Unknown | Unknown |
| `cast_address` (`(__SIZE_TYPE__ *) &half`) | Unknown | Unknown |
| `use_before_write` | Unknown | Unknown |
| `written_on_one_branch` | Unknown | Unknown |

`the_loader_refuses_every_misplaced_written_clause` checks seven loader
refusals:

- an immutable pointer;
- a scalar;
- a duplicate;
- an unknown parameter;
- an out slot;
- a return-code class;
- a non-local exit.

The same test also checks that `custody_projection` drops the clause.

## 6. Production measurement (Fluent Bit 26af7778b, unit level)

- **Inputs.**
  - `quirin-audit prepare --revision 26af7778b95dcdd148e4abe7afdddc94a7a2dcd7`
    ran with the base binary into the worktree's `private/fb-26af7778`.
    `fluent-bit-clang-source` is a real git checkout at that commit.
  - The selection is [run/selection.json](run/selection.json): every unit
    whose source passes an address to one of the declared writers (18 units).
    The linked Monkey configuration adds 30 units, and `src/flb_pack.c` is
    compiled twice (`#1`). That makes 49 units and 882 functions.
- **Route.** [scripts/run.sh](scripts/run.sh) runs `quirin-audit current
  --function-linker`, the route `prepare --run` takes, with
  `--library-providers` and `--memory-budget-mib 7168`, in one `audit` slot.
  The base side is a `git archive` of `7fce426f2`; its own
  `providers/package.py checkers` step ran first. The tip side is this
  worktree, also after `providers/package.py checkers` (exit 0).
- **Binaries.** Base `quirin-audit` sha256 `dae0feeb…`, tip `fd757aea…`. The
  tip binary was built from `cb52f665b`; the later commit changes only contracts,
  which the binary reads at run time.
- **Runs.** Both exit 0 (base 12:50-13:22Z, tip 13:22-13:44Z).
- **Comparison.** [scripts/moved.py](scripts/moved.py) produced
  [run/rows.json](run/rows.json).

A first pair of runs covered the first three writers over 16 units: source
review went from 116 to 70, with 46 removed and none added. The runs below
supersede it.

| Measure | Base | Tip |
|---|---|---|
| Source-review rows (all) | 139 | 62 |
| of them `UninitializedCallArgument` | 130 | 53 |
| Function verdicts Safe / Pending / Unknown / Unsafe | 251 / 28 / 602 / 1 | 251 / 28 / 602 / 1 |
| Custody verdict moves; custody diagnostic changes | — | 0; 0 |
| Source-review rows added | — | 0 |

The 77 removed rows, by writer. Each row's local is written by that writer
earlier in the same function:

| Writer | Rows | Units (functions) |
|---|---|---|
| `lua_tolstring` | 19 | `src/flb_lua.c` 7 (`flb_lua_tompack`, `flb_lua_tomsgpack` ×2, `try_to_convert_data_type` ×2, `try_to_convert_data_type_mpack` ×2); `fts_values.c` 12 (`from_lua`, `fts_resolve_value`, `get_child`, `new_bytes`, `parse_json`, `redact`, `value_ensure_map` ×2, `value_remove`, `value_set` ×3) |
| `luaL_checklstring` | 13 | `fts_crypto_api.c` 2, `fts_hash_api.c` 1, `fts_metric_window.c` 3, `fts_recipe.c` 3, `fts_runtime.c` 1, `fts_state.c` 1, `fts_window_runtime.c` 2 |
| `flb_input_chunk_get_tag` | 14 | `src/flb_input_chunk.c` 8 (`flb_input_chunk_map` 4, `flb_input_chunk_destroy` 4), `src/flb_engine_dispatch.c` 2, `src/flb_input_log.c` 2, `plugins/in_storage_backlog/sb.c` 2 |
| `flb_mp_validate_*_chunk` | 13 | `src/flb_input_chunk.c` `flb_input_chunk_map` (`offset` at 1438 ×2, 1445, 1448 ×2, 1471 ×2, 1478, 1481 ×2, 1496 ×2, 1529) |
| `flb_vector8_load` | 18 | `src/flb_pack.c` 5 and its second configuration `#1` 5 (`json_find_escapable_simd`, `is_float`); `src/flb_utils.c` 8 (`flb_utils_write_str_escaped`, `flb_utils_write_str_raw`) |

**Against UNINIT-ARG-CENSUS** (`1dc0278f3`, `census.json` sites, routes
core-throttle and current):

- **Class B (the census's upper bound is 97).** 16 sites cleared:
  `lua_tolstring` 7 of 7, `flb_input_chunk_get_tag` 4 of 4
  (`flb_input_chunk_destroy`), `flb_vector8_load` 5 of 5 (`flb_pack.c`).
- **Class A, cleared by the every-path writers.** 21 sites cleared:
  `flb_input_chunk_get_tag` 8 of 8; `flb_mp_validate_*` 13 of the census's 14
  `offset` sites.
- **The one `offset` site kept.** The 14th site is
  `flb_input_chunk.c:1524`, `cio_chunk_write_at(chunk, offset, NULL, 0)`. It
  stays, rightly: when the event type is none of log, metric or trace, no
  validator runs, and `offset` is uninitialized on that path.
- **Rows outside the census's sites.** The remaining 40 removed rows are the
  processor_fts units (25), `flb_input_log.c` (2), `flb_utils.c` (8) and the
  second `flb_pack.c` configuration (5).

**Verdict movement.** Of the 34 functions that lost rows, 30 lost all of
them. Each of the 30 keeps a non-Safe custody leaf: 26 are Unknown and 4 are
Pending. Examples:

- a `luaL_error` non-local exit;
- a `callback-registry-undecided` msgpack holder;
- uncontracted callees.

So no function moved from Unknown to Safe, and no unit verdict moved. The
rows themselves are discharged: these functions' remaining open leaves are
custody obligations, no longer initialization ones.

## 7. What stays open

- `OUT-PARAM-UNCONDITIONAL-WRITERS-REMAINDER` (registered): the census
  landed while this card ran, and the card then added its two every-path
  production writers (`flb_mp_validate_*`, `flb_vector8_load`). The census's
  other class-B writers (81 of 97 sites) remain. 43 of those sites are
  librdkafka unit tests, and `memcpy` does not write a whole object.
- `OUT-PARAM-WRITTEN-BODY-CHECK` (registered): in a defining unit, no
  analysis checks a `resource_written` declaration against the body. It is a
  reviewed, pinned assumption, as declared custody contracts are.

## 8. Findings

- The LuaJIT pins of `lua_tolstring` and `luaL_checklstring` were reviewed at
  1a9b0d532. The text change voided those identities, and the new pin
  records 26af7778b, the live lock set's revision. An audit at 1a9b0d532
  would hold both declarations as not in force until re-pinned there, even
  though the sources are identical.
- `resource_out_derived` declarations are withheld from the function map, so
  the source review's existing `resource_out` path never read them. The
  written path reads the retaining table for that reason. The `resource_out`
  path is unchanged.
- Sibling overlap: OUT-PARAM-ON-RETURN-INIT may need a plain write under a
  return-code class. The loader here refuses `resource_written` in a
  relational declaration, so the two cards do not collide in meaning. Both
  may touch the same lines of `source_observations.rs`.

## 9. Files likely to conflict

- `crates/qcore-c-gateway/src/index_extent/source_observations.rs` (the
  sibling OUT-PARAM-ON-RETURN-INIT).
- `proof/QCore/SourceReviewObservations.lean` and its audit.
- `providers/quirin-provider-fluent-bit/contracts.lock` and
  `contract-inventory.lock`; `providers/quirin-provider-flb-simd/contracts.lock`.
- `crates/qcore-contract/src/contract_loader.rs`.
- `crates/qcore-schemas/src/contract.rs`.
- The generated `proof/QCore.lean` and `docs/reports/INDEX.md`.

## 10. Gate

Every command ran as `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 7fce426f2 --out <worktree>/private/gate`. Logs are under the worktree's
`private/gate-1` (first run) and `private/gate` (second run).

| Step | Run 1 (tip `b9f2264d9`) | Run 2 (tip `b589ce65d`) |
|---|---|---|
| fmt, clippy (root) | exit 0 | exit 0 |
| provider fmt, clippy, package build, verify (5 packages) | exit 0 | exit 0 |
| Lean (`check_lean_audits`, all roots) | exit 0, 676 audits | exit 0, 676 audits |
| Python suite | OK, 933 tests | OK, 933 tests |
| Rust suite (`run_test_binaries.py`) | exit 0: 788 units, 11,341 passed, 0 failed, 25 ignored | not started: queued 13:48-14:48Z behind other cards' audits, then stopped as the brief directs |
| Provider workspace test, probes | not run (run 1 stopped for the census follow-up) | not run |

Targeted checks outside the gate:

- `out_param_written` (5 tests), the source-review unit tests and
  `function_linker` all pass.
- `gen_decision_vectors --check` passes.
- `contracts.py check` exits 0, and so does `package.py checkers` (tip).
- The LLP64 fixture scan counted 0.
- Windows-target (`x86_64-pc-windows-msvc`) Clippy of qcore-schemas,
  qcore-contract and qcore-c-gateway exits 0.
- `apply_amendments --check` and report hygiene pass.

Run 2 differs from run 1 only by contracts, locks and records. The Rust
suite on the final tip has not run.
