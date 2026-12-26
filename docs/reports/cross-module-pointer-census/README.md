# CROSS-MODULE-POINTER-CENSUS: Undefined Symbols and Crossing Pointer Places on Fluent Bit

Card 1 (`CROSS-MODULE-POINTER-CENSUS`) of
[docs/plans/fragment-linking/README.md](../../plans/fragment-linking/README.md).

> [!IMPORTANT]
> **Pure census — 0 verdicts moved.** This card is a read-only measurement over
> existing on-disk Fluent Bit audit reports. It changes no analyzer rule,
> contract, provider, lockfile, schema, or Lean proof, and moves **0** verdicts.

## 1. Scope and Revision Provenance

Two on-disk Fluent Bit `quirin-audit current` diagnostic reports were measured
directly by [scripts/cross_module_pointer_census.py](../../../scripts/cross_module_pointer_census.py)
(pure Python 3 stdlib):

| Label | Fluent Bit revision | On-disk selection (`invocation.json`) | Report file | Size (bytes) | Mtime (UTC) | SHA-256 | Units | Functions (`Safe / Pending / Unknown / Unsafe`) |
|---|---|---|---|---:|---|---|---:|---|
| `1a9b0d532` | `1a9b0d532ff372562f215e69d83555599bbaa06e` | `fluent-bit-plugin` (`--monkey-linked`) | `build/cycle19/clang/1a9b0d532ff372562f215e69d83555599bbaa06e/fluent-bit-clang-source/reports/resource-diagnostics.json` | 14,324,362 | `2026-12-11T08:43:51Z` | `a8070a01aab96bd197bc07e6b7214955d2c99eac034b4577a485cc25b356a0b6` | 90 | 1,407 (`369 / 0 / 1,021 / 17`) |
| `da48bebbd` | `da48bebbd878116853252914d9766491449e770f` | `fluent-bit-core-throttle` (`--monkey-linked`) | `build/cycle19/clang/da48bebbd878116853252914d9766491449e770f/fluent-bit-clang-source/reports/resource-diagnostics.json` | 91,569,287 | `2026-12-26T12:23:54Z` | `7ad4e7c207eea5c8ad0698f5984f57bd0f6a6d894e675824c6c6f7123362d028` | 316 | 5,163 (`1,563 / 357 / 3,219 / 24`) |

**Artifact completeness note:** Under `build/cycle19/clang/1a9b0d532ff372562f215e69d83555599bbaa06e/fluent-bit-clang-source/reports/`,
only the `fluent-bit-plugin` selection report (`90` units, `1,407` functions) is
present on disk — there is no full-corpus `current` report for `1a9b0d532`. The
latest Fluent Bit `da48bebbd` report on disk covers the broader
`fluent-bit-core-throttle` selection (`316` units, `5,163` functions). Both are
measured and reported side-by-side below.

### Reproduction Command

```bash
python3 scripts/cross_module_pointer_census.py \
  1a9b0d532=build/cycle19/clang/1a9b0d532ff372562f215e69d83555599bbaa06e/fluent-bit-clang-source/reports/resource-diagnostics.json \
  da48bebbd=build/cycle19/clang/da48bebbd878116853252914d9766491449e770f/fluent-bit-clang-source/reports/resource-diagnostics.json
```

(When invoked from a worktree without a local `build/` directory, pass the
absolute paths to the main checkout's `build/cycle19/clang/...` files.)

## 2. Classification Method

Every diagnostic on every `Unknown` function row (`0` Unknown rows had zero
diagnostics in either report) is classified fail-closed into one of four
crossing kinds or left in `non-crossing`:

1. **`external_callee`** — unresolved/uncontracted **cross-unit** function calls
   (`call to uncontracted function`, withdrawn contracts, `member-effect-call-refused`,
   `member-path-helper`) where the callee is **not** defined in the caller's own
   `unit_label`. Calls to uncontracted or withdrawn functions defined in the
   *same* translation unit are excluded from `external_callee` and counted
   separately as non-crossing residuals (`1,106` occurrences on `1a9b0d532`;
   `1,334` occurrences on `da48bebbd`).
2. **`global_symbol`** — explicit global / static-storage / volatile / global-retention
   blockers (`publication into static-storage object`, static-storage thread-key
   finalisers under rule 11v, `retains ... in global`, `volatile` custody).
   Intra-procedural `unknown_alias` diagnostics are *not* guessed as globals.
3. **`record_field_place`** — pointer-bearing record-field places crossing unit
   or formal boundaries (`member-release-through-formal`,
   `member-store-through-formal`, `linked-fields-release`, `field-link-escape`,
   `member-path-undecided`, `retention-in-field` / `retention-overwrite-field`,
   field-rooted container publication, `descriptor-cell-undecided`,
   `frame-interior-field-move`). Note that formal-rooted diagnostics report
   parameter-relative spellings (e.g. `buf->agg_buf`, `ctx->ha`); canonical
   cross-TU `T.f` identity unification is delivered by Card 4
   (`CROSS-MODULE-POINTER-PLACE-IDENTITY`).
4. **`callback_slot`** — function-pointer / callback slots and callback
   registries (`callback-member-open` such as `cmt.log_cb` and
   `cio_options.log_cb`, `callback-registry-undecided`, `callback-named`,
   `callback-undecided`, `callback-withdrawn`, `callback-return-out-untested`).

**Solo-blocked definition:** An `Unknown` row is **solo-blocked** by `(kind,
symbol)` iff it has at least one diagnostic and *every* diagnostic on that row
maps to that exact `(kind, symbol)` — i.e., resolving that one symbol or place
is the sole remaining blocker on that row. **Kind-only blocked** counts
`Unknown` rows where every diagnostic belongs to `kind` (possibly across
multiple distinct symbols of that same kind).

## 3. Summary by Kind

### 3.1 Fluent Bit `1a9b0d532` (`fluent-bit-plugin`, 1,021 Unknown rows / 10,501 diagnostics)

Crossing diagnostics: **1,193** (`11.4%`); non-crossing diagnostics: **9,308**
(`8,197` local/projection, `1,104` same-unit uncontracted callees, `5` non-field
retentions, `2` same-unit member-effect calls). Total solo-blocked Unknown rows
across all four kinds: **37** (`3.6%` of Unknown rows).

| Kind | Occurrences | Distinct symbols / places | Unknown rows touching kind | Kind-only blocked rows | Solo-blocked rows | Distinct solo-blocking symbols |
|---|---:|---:|---:|---:|---:|---:|
| `external_callee` | 901 | 464 | 353 | 41 | 31 | 28 |
| `global_symbol` | 16 | 4 | 11 | 2 | 2 | 1 |
| `record_field_place` | 171 | 145 | 64 | 3 | 2 | 2 |
| `callback_slot` | 105 | 26 | 27 | 3 | 2 | 2 |
| **Total (crossing)** | **1,193** | **639** | — | **49** | **37** | **33** |

Sub-kind breakdown on `1a9b0d532`:
- `external_callee`: `542` external-to-report, `356` cross-unit-in-report, `2` `member-path-helper`, `1` withdrawn-external.
- `global_symbol`: `13` `retention-in-global`, `2` `static-storage-publication`, `1` `static-thread-key`.
- `record_field_place`: `122` `member-release-through-formal`, `33` `member-store-through-formal`, `7` `member-path-undecided`, `3` `publication-into-field-container`, `2` `holder-outlives-field`, `4` other (`retention-overwrite-field`, `retention-in-field`, `publication-unnameable-field`, `descriptor-cell-undecided`).
- `callback_slot`: `57` `callback-registry-undecided`, `40` `callback-member-open`, `5` `callback-named`, `3` `callback-undecided`.

### 3.2 Fluent Bit `da48bebbd` (`fluent-bit-core-throttle`, 3,219 Unknown rows / 27,282 diagnostics)

Crossing diagnostics: **2,237** (`8.2%`); non-crossing diagnostics: **25,045**
(`23,606` local/projection, `1,261` same-unit uncontracted callees, `69`
same-unit withdrawn callees, `68` non-field retentions, `33` local
`holder-outlives`, `4` same-unit member-effect calls, `4` local container
publications). Total solo-blocked Unknown rows across all four kinds: **180**
(`5.6%` of Unknown rows).

| Kind | Occurrences | Distinct symbols / places | Unknown rows touching kind | Kind-only blocked rows | Solo-blocked rows | Distinct solo-blocking symbols |
|---|---:|---:|---:|---:|---:|---:|
| `external_callee` | 809 | 395 | 415 | 75 | 63 | 53 |
| `global_symbol` | 30 | 14 | 21 | 0 | 0 | 0 |
| `record_field_place` | 749 | 435 | 336 | 64 | 46 | 43 |
| `callback_slot` | 649 | 111 | 189 | 79 | 71 | 49 |
| **Total (crossing)** | **2,237** | **955** | — | **218** | **180** | **145** |

Sub-kind breakdown on `da48bebbd`:
- `external_callee`: `435` external-to-report, `300` cross-unit-in-report, `56` withdrawn-external, `16` withdrawn-cross-unit, `2` `member-path-helper`.
- `global_symbol`: `26` `retention-in-global`, `2` `static-storage-publication`, `1` `volatile-object`, `1` `static-thread-key`.
- `record_field_place`: `437` `member-release-through-formal`, `144` `member-store-through-formal`, `53` `linked-fields-release`, `32` `holder-outlives-field`, `20` `publication-unnameable-field`, `18` `publication-into-field-container`, `16` `retention-in-field`, `12` `field-link-escape`, `7` `member-path-undecided`, `4` `descriptor-cell-undecided`, `3` `unlink-field-mismatch`, `3` `frame-interior-field-move`.
- `callback_slot`: `462` `callback-registry-undecided`, `129` `callback-member-open`, `49` `callback-named`, `4` `callback-withdrawn`, `3` `callback-member-open-rule110`, `1` `callback-undecided`, `1` `callback-return-out-untested`.

## 4. Top Solo-Blocking Symbols and Places

### 4.1 Fluent Bit `1a9b0d532` (`fluent-bit-plugin`)

#### `external_callee` (31 solo-blocked rows across 28 symbols)

| Symbol | Solo-blocked rows | Total occurrences |
|---|---:|---:|
| `flb_log_event_decoder_destroy` | 2 | 43 |
| `cm_utils_hash_transformer` | 2 | 2 |
| `flb_ra_regex_match` | 2 | 2 |
| `mk_http_error` | 1 | 9 |
| `cm_otel_get_attributes` | 1 | 3 |
| `cm_otel_get_scope_metadata` | 1 | 2 |
| `flb_mp_accessor_create` | 1 | 2 |
| `mk_http_thread_destroy` | 1 | 2 |
| `mk_sched_worker_cb_add` | 1 | 2 |
| `cm_metrics_process` | 1 | 1 |

#### `global_symbol` (2 solo-blocked rows across 1 symbol)

| Symbol | Solo-blocked rows | Total occurrences |
|---|---:|---:|
| `global:pthread_setspecific` | 2 | 13 |

*(Other non-solo global symbols on `1a9b0d532`: `s3_worker_info` (1 occ), `server_context` (1 occ), `<static-storage:thread-key-finaliser>` (1 occ).)*

#### `record_field_place` (2 solo-blocked rows across 2 places)

| Place | Solo-blocked rows | Total occurrences |
|---|---:|---:|
| `c->cb_ctx` | 1 | 1 |
| `p->data` | 1 | 1 |

*(Highest-occurrence non-solo places on `1a9b0d532`: `cs->body` (3), `ctx->key` (3), `ctx->proxy_host` (3), `ctx->u` (3).)*

#### `callback_slot` (2 solo-blocked rows across 2 slots)

| Slot | Solo-blocked rows | Total occurrences |
|---|---:|---:|
| `callback:pthread_once:flb_net_dns_ctx_init_private` | 1 | 1 |
| `callback:pthread_once:mk_http_thread_initialize_tls_once` | 1 | 1 |

*(Highest-occurrence non-solo callback slots on `1a9b0d532`: `registry:msgpack_pack_str:mp_pck` (17), `registry:msgpack_pack_str_body:mp_pck` (15), `dh_method.dh_meth_finish` (14), `bio_st.bio_callback_ex` (11), `cio_options.log_cb` (7).)*

### 4.2 Fluent Bit `da48bebbd` (`fluent-bit-core-throttle`)

#### `external_callee` (63 solo-blocked rows across 53 symbols)

| Symbol | Solo-blocked rows | Total occurrences |
|---|---:|---:|
| `XXH_INLINE_XXH3_64bits` | 4 | 8 |
| `sscanf` | 3 | 3 |
| `flb_pipe_create` | 2 | 8 |
| `flb_task_users_release` | 2 | 7 |
| `ares_cancel` | 2 | 4 |
| `flb_chunk_trace_context_new` | 2 | 2 |
| `flb_downstream_worker_runtime_foreach` | 2 | 2 |
| `flb_json_node_obj_get_case` | 1 | 33 |
| `XXH_INLINE_XXH3_64bits_update` | 1 | 19 |
| `callback` | 1 | 11 |

#### `global_symbol` (0 solo-blocked rows; 30 occurrences across 14 symbols)

No `Unknown` row in `da48bebbd` is blocked solely by a `global_symbol` (all 21
rows touching a global symbol also carry at least one other diagnostic). Top
global symbols by total occurrence:

| Symbol | Solo-blocked rows | Total occurrences |
|---|---:|---:|
| `global:pthread_setspecific` | 0 | 13 |
| `global:flb_sched_ctx_set` | 0 | 3 |
| `global:flb_context_set` | 0 | 2 |
| `global:flb_coro_set` | 0 | 2 |
| `<static-storage:thread-key-finaliser>` | 0 | 1 |
| `config` | 0 | 1 |
| `global:append_to_ring_buffer` | 0 | 1 |
| `global:flb_cf_context_set` | 0 | 1 |

#### `record_field_place` (46 solo-blocked rows across 43 places)

| Place | Solo-blocked rows | Total occurrences |
|---|---:|---:|
| `buf->agg_buf` | 2 | 2 |
| `cmd->stream_name` | 2 | 2 |
| `map->otlp_metadata` | 2 | 2 |
| `response->body` | 1 | 5 |
| `ins->http_server_config_map` | 1 | 4 |
| `request->body` | 1 | 4 |
| `request->query_string` | 1 | 4 |
| `routes->instance` | 1 | 4 |
| `ic->trace` | 1 | 3 |
| `map->unit` | 1 | 3 |

#### `callback_slot` (71 solo-blocked rows across 49 slots)

| Slot | Solo-blocked rows | Total occurrences |
|---|---:|---:|
| `cmt.log_cb` | 11 | 61 |
| `cio_options.log_cb` | 6 | 30 |
| `registry:msgpack_pack_map:mp_pck` | 3 | 46 |
| `<callback-member-open:rule110>` | 3 | 3 |
| `registry:msgpack_pack_array:mp_pck` | 2 | 29 |
| `registry:msgpack_pack_int64:mp_pck` | 2 | 4 |
| `registry:msgpack_pack_double:mp_pck` | 2 | 3 |
| `registry:msgpack_pack_str_with_body:mp_pck` | 1 | 47 |
| `registry:msgpack_pack_uint64:mp_pck` | 1 | 18 |
| `registry:msgpack_pack_str_body:context->packer` | 1 | 7 |

## 5. Implications for Cards 2–6

1. **Immediate solo-blocked leverage on `da48bebbd` (`180` rows total):**
   `callback_slot` (`71` solo-blocked rows, led by `cmt.log_cb` with `11` and
   `cio_options.log_cb` with `6`), `external_callee` (`63` solo-blocked rows),
   and `record_field_place` (`46` solo-blocked rows) are the three dominant
   single-blocker pools.
2. **Card 2 (`FRAGMENT-SYMBOL-TABLE`) & Card 3 (`FRAGMENT-PARTIAL-LINK`):**
   Persisting cross-unit callee relocations and resolving them via executable
   link facts (`quirin-link-resolution/1`) targets the `31` (`1a9b0d532`) / `63`
   (`da48bebbd`) solo-blocked `external_callee` rows (and up to `41` / `75`
   callee-only rows once multiple callees in the same function are resolved).
3. **Card 4–6 (`CROSS-MODULE-POINTER-*`):** Record-field places (`46` solo-blocked
   rows, `64` kind-only rows on `da48bebbd`) and open callback-member slots
   (`cmt.log_cb`, `cio_options.log_cb`) confirm why canonical cross-TU `T.f`
   identity (Card 4) and closed-world single-owner/single-releaser use summaries
   (Cards 5–6) are the right first discharge targets.

## 6. Verification

- Census script: `python3 scripts/cross_module_pointer_census.py ...` — exit `0`.
- Report hygiene: `python3 scripts/check_report_hygiene.py` — exit `0`.
- Verdict movement: **0 verdicts moved** (pure census).
