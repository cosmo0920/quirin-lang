# Fluent Bit plugin and chunk lifecycle: what is modelled, and where

Card FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT, base `99e33064a`. The census reads
source, contracts and rules only. It does not measure verdicts. A "current
result" column quotes the report that owns the figure.

Revisions: `046accf6` (the live system inputs,
`private/fb-046accf6/fluent-bit-clang-source`) and `1a9b0d532` (the
`private/fb-1a9b0d532` preparation). `66910c10` (the pinned corpus) has no
plain checkout on this host. Its only in-tree bytes are the three vendored
ChunkIO units under `compiler/tests/fixtures/pinned/fluent-bit/`, and their
`cio_chunk.c` lines match `046accf6`. Line numbers are written
`@046accf6/@1a9b0d532`.

A contract counts only where it is pinned at the audited revision (rule of
card W45-CONTRACT-REVISION-MODE). A pin list names the revisions in the
provider's `contracts.lock` identities. "Comment" means the name appears only
in `.qv` prose.

## Routes

The columns (a) to (d) below refer to these four routes:

* (a) is the standard `quirin-audit current` per-unit route.
* (b) is `quirin-audit current --function-linker`. This is the default of
  `prepare --run` since 2026-12-04.
* (c) is the pinned corpus route (`quirin-audit pinned`, measured by
  `measure --declared`).
* (d) is the chunk-lifecycle accounting of W42/W43
  (`compiler/src/verifier_plugins/chunkio/pinned_lifecycle.rs`,
  `qcore_verification::chunk_lifecycle_coverage`, `qcore_core::chunk_lifecycle`).

| Analysis | (a) | (b) at base | (b) after this card | (c) | (d) |
|---|---|---|---|---|---|
| Per-unit typed custody analysis under the pinned contracts | yes | yes (Stage 1 worker) | yes | yes | no |
| Certificate context recheck (G1), enumeration gate, withheld `Pending`, build-exclusion reason, dependency-binding fold (`projection.rs`) | yes | **no**: the analysis status is admitted as is | yes: the worker runs the standard projection, and its row floors the linked verdicts | yes | no |
| `10p` loop-owner / `10q` condvar-join census facts (`sync_prepass`, rules 10p, 10q) | yes, since `894306418` | no: every call refuses (fail-closed) | yes: computed once, handed to the workers | yes | no |
| `12n` member-facts pre-pass and run fold; result-state fold (rules 12n, 12o, 14e) | yes | **no fold**: a unit decides over its own set | fail-closed: a `Safe`/`Pending` function resting on such a declaration is `Unknown` | yes | no |
| Loop-lifetime fold (`loop_lifetime_fold`) | yes | **no** | yes, with no run evidence, so every row with a lifetime root is demoted | yes | no |
| Refuted-contract withdrawal (W45-REFUTED-CONTRACT-WITHDRAWAL) | two phases, every unit typed | surgical relink by token-only re-analysis | two phases, every unit re-extracted under the table; a relink never improves the typed floor | yes | no |
| Unit preconditions: unresolved library evidence, Monkey copy mismatch, pinned source bytes | yes | **no** | yes | yes | n/a |
| Bounds / null / loop-measure selections, ledger (rule 92), outer projection (rule 31), user checker plugins | opt-in | silently absent | refused by name | opt-in | no |
| Cross-unit link premise (rule 40) | with link standing | homes only | homes only, never above the Stage 1 row | n/a | no |
| Chunk lifecycle composition (nine legs, W42/W43) | no | no | no | no | **only here, from tests** (`compiler/tests/chunk_lifecycle_coverage.rs`, `compiler/tests/unit/pinned_lifecycle.rs`) |

Rows (b) at base marked **no** let the linker publish a verdict better than
(a). Rule 110 makes those defects. The path-gap measurement is in the
[report](README.md#path-gap-measurement).

## Plugin lifecycle

| Step | Functions | Contracts (pin) | Rules / analyses | Current result | Not modelled |
|---|---|---|---|---|---|
| P1 create | `flb_input_new` flb_input.c:326/352; `flb_filter_new` flb_filter.c:436/447; `flb_output_new` flb_output.c:755/1221; `flb_processor_create` :589/772, `_unit_create` :617/800, `_instance_create` :2144/3242; `flb_custom_new` flb_custom.c:157; `flb_create` flb_lib.c:145/147 | `flb_input_new` and `flb_create` in `input_instance.qv`: every custody clause is review-held (`resource_review_pending`, three `rewrite_before_acceptance`) (046accf6, 1a9b0d532, 34155955, 66910c10). The bounds view (`null_deref.qv`) declares input/filter/output new | 10p list-head creation derivation (census); (a)(b)(c) per unit | At most `Pending` (review hold) | Custody of filter/output/processor/custom create |
| P2 configure | `flb_{input,filter,output,custom}_set_property` flb_input.c:796/826, flb_filter.c:327/338, flb_output.c:1015/1511, flb_custom.c:60; `flb_*_property_check` flb_lib.c, `flb_*_plugin_property_check` | input/filter/output `set_property`: borrowed ×3, no return (1a9b0d532 only). `flb_service_set`/`flb_config_set_property` are review-held | 10p literal-keyed setter keys | Not determined per function | custom `set_property`, every `property_check`; nothing in force at 046accf6/66910c10 |
| P3 init | `flb_input_instance_init` flb_input.c:1566/1609; `flb_input_init_all` :2057/2128; `flb_filter_init_all` :703/714; `flb_output_init_all` :1523/2063; `flb_custom_init_all` :293; `flb_processor_init` :1236/1543, `_instance_init` :2303/3402; `flb_{input,output,filter,custom}_set_context` | **None**. `plugin_ctx_slist_upstream.qv` states that the `set_context` transfer into `ins->context` (released in `cb_exit`) is deliberately omitted. `cb_init` dispatch is named in a comment only | 10p hop V / P-CALLBACK-INSTANCE (census); 12n member closure; 11p | Not determined | **`cb_init` and context custody** (decision needed; see follow-ups) |
| P4 collectors / threads | `flb_input_set_collector_{time,event,socket}` flb_input.c:2273/2347, 2294/2368, 2313/2387; `flb_input_collector_start` :2378/2452; `flb_input_collectors_start` :2920/2998; collector `running/pause/delete/resume` :2964/3042, 3158/3249, 3197/3288, 3218/3309; `flb_input_thread_instance_init` flb_input_thread.c:615/636; `input_thread` :318/328; `flb_output_thread_pool_create/_start` flb_output_thread.c:467/705, 654/990; `flb_start` flb_lib.c:1012/996; `flb_lib_worker` :917/904; `flb_engine_start` flb_engine.c:1120/1256 | `input_collector_registration.qv`: the three setters register `flb_input_collector.cb_collect`. `loop_owner.qv`: `resource_loop_owner` on running/pause/resume/delete. `lib_engine_thread.qv`: `flb_start` `resource_lifecycle(ctx,start)` plus a review hold (all four pins) | 10p, 10q (L1-L7), 12n, 13w through `sync_prepass` on (a)(c), and after this card on (b) | Collector operations are discharged only where the census derives the owner (the in_tail test's 3 sites; [W47 arms](../archive/waves-40-47/w47-loop-owner-predefined-macro-arms/README.md)) | `collector_start`, `collectors_start`, `input_thread_instance_init`, output thread pool create/start, `flb_engine_start` custody, `flb_lib_worker` |
| P5 flush / filter / process | `flb_output_task_flush` flb_output.c:466/826; `flb_output_thread_pool_flush` flb_output_thread.c:438/669 (signature changed: three formals at 046accf6, one `struct flb_output_dispatch *` at 1a9b0d532); new at 1a9b0d532: `flb_output_dispatch_create/destroy/post_result` flb_output.c:904/927/933; `flb_filter_do` flb_filter.c:121/122; `flb_processor_run` :1317/2110 | `output_singleplex.qv` counted-user exits (046accf6, 1a9b0d532, 66910c10). `task_users.qv` declares `flb_output_thread_pool_flush` as borrowed ×3 and carries a 1a9b0d532 identity although its signature there has one formal (follow-up). `flb_output_dispatch_destroy` is released (1a9b0d532) | 12n, 13u | See C5 | **`flb_filter_do`, `flb_processor_run`, `flb_output_dispatch_create`** |
| P6 pause / resume | `flb_input_pause/resume` flb_input.c:3074/3158, 3100/3188; `flb_input_pause_all` :3118/3209; `flb_input_thread_instance_pause/resume` flb_input_thread.c:526/547, 555/576; no output pause at either revision | Undeclared on purpose: hop V dispatches a plugin callback (W47-LOOP-OWNER-UNDECLARABLE-OPERATIONS). Bounds view only | 10p, 10j; `control_completion` (`qcore_core::loop_owner`) | tail-pause slice: 404 rows, 58/4/341/1 published | `flb_input_pause_all`; custody of pause/resume |
| P7 exit | `flb_input_instance_exit` flb_input.c:2127/2200; `flb_input_exit_all` :2145/2219; `flb_filter_instance_exit` :406/417; `flb_filter_exit` :418/429; `flb_output_exit` flb_output.c:644/1084; `flb_custom_instance_exit` :127, `flb_custom_exit` :139; `flb_processor_instance_exit` :2214/3313; `flb_input_thread_instance_exit` :580/601; `flb_output_thread_pool_destroy` :618/920; `flb_stop` flb_lib.c:1040/1024; `flb_engine_exit` :1729/2038; `flb_engine_shutdown` :1665/1932 | `flb_stop` `resource_lifecycle(ctx,stop)` plus a review hold; thread exit and pool destroy are review-held (join result ignored); `flb_output_exit` and `flb_input_exit_all` are deliberately undeclared (rule 43 ElementsReleased); `flb_engine_exit` is borrowed (1a9b0d532) | 10q, 43, 46 | Native observation only (W47 double stop: 240 runs, no verdict) | **`cb_exit`**; filter/custom/processor exit; `flb_engine_shutdown` custody |
| P8 destroy | `flb_input_instance_destroy` flb_input.c:1152/1182; `flb_output_instance_destroy` flb_output.c:544/951; `flb_filter_instance_destroy` :726/737; `flb_custom_instance_destroy` :344; `flb_processor_destroy` :1855/2947, `_instance_destroy` :2361/3465, `_unit_destroy` :1167/1350; `flb_input_collector_destroy` :3140/3231; `flb_destroy` flb_lib.c:230/232; `flb_lib_free` :784/771 | `teardown_destroy.qv`: input/output instance destroy are retaining, 35 clauses each (046accf6, 1a9b0d532, 90978ac6; **not 66910c10**). `flb_input_collector_destroy` is released. `flb_destroy` has a lifecycle destroy clause plus a review hold | 30, 43, 46, 91, 10q; system-teardown selection | Not determined per function | filter/custom/processor instance destroy |

## Chunk lifecycle

| Step | Functions | Contracts (pin) | Rules / analyses | Current result | Not modelled |
|---|---|---|---|---|---|
| C1 create | `flb_input_chunk_create` flb_input_chunk.c:2518/2569; `input_chunk_get` :2823/2763; `cio_chunk_open` cio_chunk.c:30/31; `cio_memfs_open` :30/31; `cio_file_open` cio_file.c:636/921 | `cio_chunk_open`: borrowed ×6, `return_owned(nullable)` (046accf6, 1a9b0d532, 66910c10). create and get are named in comments only | 5k, 90; (d) composition | (d): **0 Safe / 96 Unknown** over 30 `cio_chunk.c` and 66 `flb_input_chunk.c` functions at 66910c10, nine legs outstanding each ([W43](../w43-chunk-source-profile/README.md)); `input_chunk_get` reaches 0 of 9 legs | create/get undeclared by design (class c, blocked by own body) |
| C2 append | `flb_input_chunk_append_raw` :3786/3723; `flb_input_chunk_write` :792/781; `cio_chunk_write` cio_chunk.c:211/310 | None (comments only) | 11l, 92 (opt-in ledger on (a)) | system: 10 declared ledger site configurations certified | **custody of the whole append path** |
| C3 route mask | `flb_routes_mask_set_by_tag` :49, `_set_bit` :97, `_clear_bit` :125, `_get_bit` :154, `_is_empty` :175; `flb_router_match/connect` flb_router.c:140/144, 147/151; `flb_input_chunk_update_output_instances` :3979/3916; new at 1a9b0d532: `flb_router_condition_create/destroy` | `routes_mask.qv`: `set_by_tag`, `is_empty` (three pins), `clear_bit` (1a9b0d532); `get_bit` (1a9b0d532); `update_output_instances` (046accf6, 1a9b0d532) | none specific | Not determined | `set_bit`, `flb_router_*` |
| C4 task create | `flb_task_create` flb_task.c:551/584; `task_alloc` :440/471 | None | system route rows | fb-retry-lifecycle: custody 122/0/322/4 | **contract for task create** |
| C5 dispatch | `flb_engine_dispatch` flb_engine_dispatch.c:360/413; `tasks_start` :240/280; `flb_engine_dispatch_retry` :86; `flb_task_users_inc/dec` flb_task.h; new at 1a9b0d532: `flb_task_route_{get,defer,resume,cancel_deferred,queue,complete,unqueue}` flb_task.c:1026-1156 | `task_users.qv` counted users added/dropped; dec also has a release-check literal (three pins) | 46, 91 | As C4 | dispatch, `tasks_start`, `dispatch_retry`, every `flb_task_route_*` |
| C6 retry | `flb_task_retry_create` :317/332; `_count` :399/430; `_destroy` :269/284; `_reschedule` :291/306; `_clean` :419/450; `_get` new at 1a9b0d532 | `retry_count`/`retry_destroy` are user-neutral (three pins); `retry_clean` is deliberately undeclared | 43, 46, 91 | As C4 | `retry_create`, `retry_reschedule`, `retry_get` |
| C7 release / destroy | `flb_task_destroy` flb_task.c:899/959; `flb_input_chunk_destroy` :2716/2656; `_destroy_corrupted` :2635/2575; `flb_input_chunk_release_lock` :3896/3833; `cio_chunk_close` :111/112; `cio_memfs_close` :66/71; `cio_file_close` :961/1247; `flb_engine_destroy_tasks` :136/140 | `flb_task_destroy` is retaining, 7 clauses (four pins). `flb_input_chunk_destroy` is unpublished+released (three pins, one trusted assumption). `release_lock` field contract; `cio_chunk_close` released (three pins); `cio_memfs_close` | 43, 46, 91, 30, 90; (d) | (d): `cio_chunk_close`, `cio_chunk_close_stream` destruction-dependent, 9/9 legs outstanding, Unknown | `destroy_corrupted`, `cio_file_close`; legs of every other row |
| C8 ChunkIO up/down | `cio_chunk_up/down/up_force` cio_chunk.c:573/680, 556/663, 590/697; `cio_file_up/down` cio_file.c:889/1175, 920/1206; `flb_input_chunk_set_up/down/set_up_down` :3182/3089, 3173/3080, 3140/3047 | `chunk_residency.qv` (retaining; trusted assumptions read at 66910c10): `down`, `up_force` (046accf6, 1a9b0d532); `up`, `file_up/down` (1a9b0d532 only); `flb_input_chunk_down` borrowed | 11r, 12k | Not determined | `flb_input_chunk_set_up`, `set_up_down`; residency at 046accf6 for `cio_chunk_up` |
| C9 storage backlog | `plugins/in_storage_backlog/sb.c` (identical lines): `sb_segregate_chunks` :376, `sb_release_output_queue_space` :525, `cb_queue_chunks` :581, `cb_sb_init` :728, `cb_sb_exit` :793; `flb_storage_create/destroy/input_create/input_destroy` flb_storage.c:663, 981, 527, 625 | `storage_backlog.qv`: 12 checked specifications (`resource_body_checked`, withdrawn when a body disagrees); three pinned at all three revisions | 90, 92, 43 | fb-chunk-lifecycle-contracts: sb.c 6 Safe / 14 Unknown, flb_input_chunk.c 16/48; 8 specifications withdrawn by their bodies | `flb_storage_*` lifecycle, `cb_sb_init`/`cb_sb_exit` |

## Threads, where a lifecycle crosses them

Collector registration (P4) and the engine-thread start/stop (P4, P7) are the
only crossings any rule models. They use 10p hops S/V/R/L/F, the 10q
lifecycle L1-L7 and the condvar/join census. The output thread pool's flush
handoff (P5, `flb_output_thread_pool_flush`: a cross-unit premise no analysed
body checks, W45-FB-THREAD-POOL-FLUSH-UNCHECKED) and the input thread's chunk
appends (C2 under `flb_input_thread`) cross threads with no model.

## Not modelled anywhere

The following steps have no contract, rule or route analysis. Each one is a
follow-up in the report's
[`integration-amendments.json`](integration-amendments.json).

* The filter, processor and custom plugin lifecycles end to end.
* `cb_init`/`cb_exit` context custody. Deciding it needs a semantic choice
  about what `cb_exit` may do to `ins->context` while the caller still holds
  the instance.
* Input-collector start (`flb_input_collector_start`,
  `flb_input_collectors_start`).
* Output thread pool create/start.
* Task create and dispatch (`flb_task_create`, `task_alloc`, `tasks_start`,
  `flb_task_route_*`).
* The custody of the chunk append path.
* `flb_storage_*`.
* The nine composition legs for every chunk row except the two `cio_chunk.c`
  closes. Those legs are also measured only from tests.
