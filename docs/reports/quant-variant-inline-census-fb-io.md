# Card QVI5: Fluent Bit I/O, Engine, HTTP, TLS, and LogEvent `static inline` Census for `quant variant`

**Source root:** `/home/cosmo/Documents/GitHub/qcore-c/build/cycle19/clang/da48bebbd878116853252914d9766491449e770f/fluent-bit-clang-source/fluent-bit-clang-source` (Fluent Bit revision `da48bebbd878116853252914d9766491449e770f`)
**Headers audited (18):** `include/fluent-bit/flb_{input,input_chunk,output,output_thread,engine,http_common,http_client,log_event_decoder,log_event_encoder,task,router,storage,ring_buffer,record_accessor,network,connection}.h` and `include/fluent-bit/tls/{flb_tls,flb_tls_info}.h`.

**Header coverage:**
- **13 headers** contain zero `static inline` / `static FLB_INLINE` definitions: `flb_input_chunk.h`, `flb_output_thread.h`, `flb_engine.h`, `flb_http_common.h`, `flb_http_client.h`, `flb_log_event_decoder.h`, `flb_log_event_encoder.h`, `flb_ring_buffer.h`, `flb_record_accessor.h`, `flb_network.h`, `flb_connection.h`, `tls/flb_tls.h`, `tls/flb_tls_info.h`.
- **1 header** contains only a pointer-returning `static inline` definition: `flb_storage.h` (`flb_storage_get_type` returns `char *`).
- **4 headers** (`flb_input.h`, `flb_output.h`, `flb_task.h`, `flb_router.h`) contain **17** `static inline` / `static FLB_INLINE` functions returning signed `int` (0 returning `ssize_t`): **2 admissible** for `quant variant` (`custody(context)` on `ne 0`), **15 must-refuse**.

---

## 1. Summary Table of Verified `static inline` / `static FLB_INLINE` Functions Returning Signed `int` / `ssize_t`

| File:Line | Signature | Wrapped Callee(s) | Intervening Statements | Classification & Rationale |
| :--- | :--- | :--- | :--- | :--- |
| `include/fluent-bit/flb_input.h:741` | `static FLB_INLINE int flb_input_is_threaded(struct flb_input_instance *ins)` | none | field read `ins->is_threaded` | **Must-refuse** — pure scalar getter; no conditional custody/out/written effect. |
| `include/fluent-bit/flb_input.h:791` | `static inline int flb_input_buf_paused(struct flb_input_instance *i)` | none | status comparisons on `i->mem_buf_status`, `i->storage_buf_status` | **Must-refuse** — pure predicate (`FLB_TRUE`/`FLB_FALSE`); borrows `i`. |
| `include/fluent-bit/flb_input.h:803` | `static inline int flb_input_paused(struct flb_input_instance *i)` | `flb_input_buf_paused` | `#ifdef FLB_HAVE_METRICS` check of `i->rate_gate_status` | **Must-refuse** — pure predicate; borrows `i`. |
| `include/fluent-bit/flb_input.h:818` | `static inline int flb_input_is_parser_property(struct flb_input_instance *ins, const char *key)` | `strncasecmp` | bitmask test `(ins->flags & FLB_INPUT_PARSER_LIMITS) != 0` | **Must-refuse** — pure predicate; borrows `ins` and `key`. |
| `include/fluent-bit/flb_input.h:823` | `static inline int flb_input_config_map_set(struct flb_input_instance *ins, void *context)` | `flb_config_map_set` (up to 3 sequential calls) | guards on `ins->config_map`, `ins->net_config_map`, `ins->http_server_config_map && ins->http_server_config`; early `-1` returns; `ret = -1` default when all maps are NULL | **Must-refuse** — `flb_config_map_set` borrows all args and performs partial member writes; multi-step partial mutation persists if a later call returns `-1`; no custody/out/whole-object write. |
| `include/fluent-bit/flb_output.h:642` | `static FLB_INLINE int flb_output_set_successful_route_data(struct flb_output_flush *out_flush, int records, size_t bytes)` | none | null/bounds guard `out_flush == NULL \|\| records < 0`; 3 scalar field stores on `out_flush` | **Must-refuse** — partial scalar field mutation on borrowed `out_flush`; not whole-object `written`, `out`, or `custody`. |
| `include/fluent-bit/flb_output.h:681` | `static FLB_INLINE int flb_output_set_retry_context(struct flb_output_flush *out_flush, void *context, void (*destroy)(void *), int records, size_t bytes)` | `flb_task_set_route_retry_context` | `flb_task_acquire_lock(out_flush->task)` before; `flb_task_release_lock(out_flush->task)` after (disjoint from `context` and `result`; preserves exact `0`/`-1` return) | **Admissible (`custody(context)`)** — on `0`, route takes ownership of `context` (destroyed by `destroy` on replacement or `flb_task_destroy` at `src/flb_task.c:990-992`); on `!= 0` (`-1`), caller retains `custody(context)`. Used with delayed test in `plugins/out_opensearch/opensearch.c:1312` and `plugins/out_es/es.c:1648`. See caveats in §2. |
| `include/fluent-bit/flb_output.h:700` | `static FLB_INLINE int flb_output_clear_retry_context(struct flb_output_flush *out_flush)` | `flb_output_set_retry_context` | none (passes literal `NULL, NULL, 0, 0`) | **Must-refuse** — no custody/out/written subject parameter (`out_flush` borrowed). |
| `include/fluent-bit/flb_output.h:706` | `static FLB_INLINE int flb_output_is_threaded(struct flb_output_instance *ins)` | none | field read `ins->is_threaded` | **Must-refuse** — pure scalar getter; borrows `ins`. |
| `include/fluent-bit/flb_output.h:1492` | `static inline int flb_output_coros_size(struct flb_output_instance *ins)` | `flb_output_is_threaded`, `flb_output_thread_pool_coros_size`, `mk_list_size` | branch on `flb_output_is_threaded(ins) == FLB_TRUE` | **Must-refuse** — pure count query; borrows `ins`. |
| `include/fluent-bit/flb_output.h:1527` | `static inline int flb_output_config_map_set(struct flb_output_instance *ins, void *context)` | `flb_config_map_set` (up to 3 sequential calls) | guards on `ins->config_map`, `ins->net_config_map`, `ins->http_server_config_map && ins->http_server_config`; early `-1` returns; returns `0` if all maps NULL | **Must-refuse** — same as `flb_input_config_map_set`: borrowed partial writes across up to 3 calls; no custody/out/whole-object write. |
| `include/fluent-bit/flb_task.h:206` | `static inline int flb_task_is_releasable(struct flb_task *task)` | `mk_list_is_empty` | checks `task->users == 0 && task->deferred_routes == 0` | **Must-refuse** — pure predicate; borrows `task`. |
| `include/fluent-bit/flb_task.h:247` | `static FLB_INLINE int flb_task_get_active_route_count(struct flb_task *task)` | none | `mk_list_foreach` loop counting `route->status == FLB_TASK_ROUTE_ACTIVE` | **Must-refuse** — pure count query; borrows `task`. |
| `include/fluent-bit/flb_task.h:327` | `static FLB_INLINE int flb_task_get_route_data(struct flb_task *task, struct flb_output_instance *o_ins, int *records, size_t *bytes)` | none | NULL guard on `records`/`bytes`; `mk_list_foreach` lookup; stores `*records = route->records; *bytes = route->bytes;` on match (`0`), else `-1` | **Must-refuse (single-subject `quant variant` limit)** — writes **two** independent out-parameters (`records` and `bytes`) on `0`. `lower_quant_variant_block` rejects multiple subjects and forbids combining `quant variant` with `resource_on_return`. Retain its existing multi-parameter `C04.13.3` contract in `providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_task.qv:263-276`. |
| `include/fluent-bit/flb_task.h:379` | `static FLB_INLINE int flb_task_set_route_retry_context(struct flb_task *task, struct flb_output_instance *o_ins, void *context, void (*destroy)(void *), int records, size_t bytes)` | indirect `route->retry_context_destroy` (on replacing an existing different non-NULL context) | `mk_list_foreach` scan of `&task->routes`; optional old-context destroy; installs `context`, `destroy`, `records`, `bytes` and returns `0`, else `-1` | **Admissible (`custody(context)`)** — on `0`, route assumes custody of `context` (released via `destroy` on replacement or `flb_task_destroy`); on `!= 0` (`-1`), route is not found and caller retains `custody(context)`. See caveats in §2. |
| `include/fluent-bit/flb_task.h:411` | `static FLB_INLINE int flb_task_clear_route_retry_context(struct flb_task *task, struct flb_output_instance *o_ins)` | `flb_task_set_route_retry_context` | none (passes literal `NULL, NULL, 0, 0`) | **Must-refuse** — no custody/out/written subject parameter; already contracted as borrowed-only in `flb_task.qv:309-316`. |
| `include/fluent-bit/flb_router.h:68` | `static inline int flb_router_match_type(int in_event_type, struct flb_output_instance *o_ins)` | none | event-type flag checks on `o_ins->event_type` | **Must-refuse** — pure predicate (`FLB_TRUE`/`FLB_FALSE`); borrows `o_ins`. |

---

## 2. Ready-to-Use Contract Snippets for Admissible Candidates

### Fail-Closed Scope & NOT CLAIMED Caveats

Both admissible functions (`flb_task_set_route_retry_context` and `flb_output_set_retry_context`) share the same custody-transfer protocol and carry the following explicit boundary assumptions (trusted assumptions at `§C04.13.2a` / `§C04.23` strength):

- **Non-NULL destructor requirement:** `flb_task_destroy` (`src/flb_task.c:990-992`) and replacement (`include/fluent-bit/flb_task.h:394-398`) invoke `route->retry_context_destroy(route->retry_context)` only when `route->retry_context_destroy != NULL`. Calling either function with an owned non-NULL `context` and `destroy == NULL` is NOT claimed leak-free.
- **Indirect destructor call:** Replacing a previously installed `route->retry_context` calls the function pointer `route->retry_context_destroy` directly; its behavior is not verified beyond the contract assumption.
- **Wrapper dereference precondition:** `flb_output_set_retry_context` dereferences `out_flush->task` and `out_flush->o_ins` without a NULL check on `out_flush` or `out_flush->task` (precondition; NOT CLAIMED).
- **Subject parameter mode:** Per `§C04.13.2a` and `quant_variant_loader.rs`, `context` MUST NOT also declare `resource_borrowed(context)`; all non-subject parameters remain unconditionally `resource_borrowed`, paired with `ensures normal resource_return_none();`.

### 2.1 Inline `quant variant { ... };` Form

```qv
extern fn flb_task_set_route_retry_context(task: ptr<mut, u8>,
                                           o_ins: ptr<mut, u8>,
                                           context: ptr<mut, u8>,
                                           destroy: ptr<const, u8>,
                                           records: i32,
                                           bytes: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(o_ins);
    ensures normal resource_borrowed(destroy);
    ensures normal resource_borrowed(records);
    ensures normal resource_borrowed(bytes);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) carries none;
        on_return(ne, 0) carries custody(context);
    };
};

extern fn flb_output_set_retry_context(out_flush: ptr<mut, u8>,
                                       context: ptr<mut, u8>,
                                       destroy: ptr<const, u8>,
                                       records: i32,
                                       bytes: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out_flush);
    ensures normal resource_borrowed(destroy);
    ensures normal resource_borrowed(records);
    ensures normal resource_borrowed(bytes);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) carries none;
        on_return(ne, 0) carries custody(context);
    };
};
```

### 2.2 Custody-Trait (`trait ...: quant_variant`) Form (`§C04.13.2a` item 7 / `§C04.23`)

```qv
trait RouteRetryContextCustody: quant_variant {
    quant #overwritable;
    subject: formal = context;
    success_op: op = eq;
    success_code: int = 0;
    success_fragment: fragment = none;
    failure_fragment: fragment = custody;
};

impl RouteRetryContextCustody for flb_task_set_route_retry_context {
};

impl RouteRetryContextCustody for flb_output_set_retry_context {
};

extern fn flb_task_set_route_retry_context(task: ptr<mut, u8>,
                                           o_ins: ptr<mut, u8>,
                                           context: ptr<mut, u8>,
                                           destroy: ptr<const, u8>,
                                           records: i32,
                                           bytes: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(o_ins);
    ensures normal resource_borrowed(destroy);
    ensures normal resource_borrowed(records);
    ensures normal resource_borrowed(bytes);
    ensures normal resource_return_none();
    quant #via RouteRetryContextCustody;
};

extern fn flb_output_set_retry_context(out_flush: ptr<mut, u8>,
                                       context: ptr<mut, u8>,
                                       destroy: ptr<const, u8>,
                                       records: i32,
                                       bytes: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out_flush);
    ensures normal resource_borrowed(destroy);
    ensures normal resource_borrowed(records);
    ensures normal resource_borrowed(bytes);
    ensures normal resource_return_none();
    quant #via RouteRetryContextCustody;
};
```
