# Quant Variant Delayed-Test Return-Code Census — Fluent Bit Core Engine & Network (Card QV8)

**Audited source revision:** Fluent Bit `da48bebbd878116853252914d9766491449e770f`
**Source root:** `build/cycle19/clang/da48bebbd878116853252914d9766491449e770f/fluent-bit-clang-source/fluent-bit-clang-source`
**Audited files (6):**
- `src/flb_engine.c` (2,062 lines)
- `src/flb_network.c` (2,530 lines)
- `src/flb_input_chunk.c` (3,962 lines)
- `src/flb_storage.c` (1,002 lines — **0 delayed-test sites**; all `int`-returning status calls at L382, L425, L431, L651, L727, L760, L928 are immediately tested)
- `src/flb_scheduler.c` (1,010 lines)
- `src/aws/flb_aws_aggregation.c` (238 lines)

---

## 1. Summary Table of Verified Delayed-Test Call Sites

| # | File:Line | Caller | Callee | Return Var | Intervening Statement(s) & Kind | Branch Condition (Line) | Delayed-Test Eligibility (Fail-Closed) |
|---|-----------|--------|--------|------------|---------------------------------|-------------------------|----------------------------------------|
| 1 | `src/flb_input_chunk.c:2787` | `input_chunk_get` | `flb_hash_table_get` | `int id` | `pthread_mutex_unlock(&in->metrics_chunk_lock);` (L2789) — **mutex unlock** (+ `if/else if` join with L2782/L2792/L2796) | `if (id >= 0)` (L2800) | **Admissible (disjoint)** — unlock touches `&in->metrics_chunk_lock`, disjoint from out-slots `ic` and `out_size`. |
| 2 | `src/flb_network.c:1866` | `net_bind_unix_long` | `open` | `int directory_fd` | `flb_free(directory);` (L1867) — **disjoint cleanup** | `if (directory_fd == -1)` (L1868) | **Admissible (disjoint)** — frees path buffer `directory`, disjoint from returned descriptor `directory_fd` (`>= 0` vs `-1`). |
| 3 | `src/flb_network.c:1392` & `1397` | `flb_net_tcp_connect` | `flb_net_getaddrinfo` / `getaddrinfo` | `int ret` | `if (use_async_dns) { ... } else { ... }` merge across two callees (L1395–L1398) | `if (ret)` (L1400) | **Refuse single-callee witness (multi-callee join)** — `&res` is untouched before L1400, but the two arms produce different custody kinds (`flb_net_free_translated_addrinfo` vs `freeaddrinfo`); must fail closed unless joined under a unified variant. |
| 4 | `src/flb_network.c:605` | `net_connect_async` | `mk_event_add` | `int ret` | `u_conn->event.priority = FLB_ENGINE_PRIORITY_CONNECT;` (L611) — **struct field write on subject** | `if (ret == -1)` (L613) | **MUST REFUSE (touches subject)** — mutates `.priority` on `data` (`&u_conn->event`) while the `ret` witness is still sealed. |
| 5 | `src/flb_network.c:1037` | `flb_dns_ares_socket` | `mk_event_add` | `int result` | `lookup_context->response_event.priority = FLB_ENGINE_PRIORITY_DNS;` (L1039) — **struct field write on subject** | `if (result)` (L1040) | **MUST REFUSE (touches subject)** — mutates `.priority` on `data` (`&lookup_context->response_event`) before testing `result`. |
| 6 | `src/flb_engine.c:336` | `flb_engine_flush_timer_reset` | `mk_event_timeout_create` | `config->flush_fd` (`int`) | `event->priority = FLB_ENGINE_PRIORITY_FLUSH;` (L340) — **struct field write on subject** | `if (config->flush_fd == -1)` (L342) | **MUST REFUSE (touches subject + member LHS)** — mutates `event->priority` and stores status into heap struct member `config->flush_fd` instead of a protected automatic local. |
| 7 | `src/flb_engine.c:348` | `flb_engine_flush_timer_reset` | `mk_event_timeout_create` | `config->flush_fd` (`int`) | `event->priority = FLB_ENGINE_PRIORITY_FLUSH;` (L352) + fallback `if` exit | `if (config->flush_fd == -1)` (L355) | **MUST REFUSE (touches subject + member LHS + conditional overwrite)** — same as #6, inside a conditional fallback branch. |
| 8 | `src/flb_scheduler.c:133` | `schedule_request_now` | `mk_event_timeout_create` | `flb_pipefd_t fd` (`int`) | `event->priority = FLB_ENGINE_PRIORITY_CB_SCHED;` (L134) — **struct field write on subject** | `if (fd == -1)` (L135) | **MUST REFUSE (touches subject)** — mutates `event->priority` on `data` (`event`) before testing `fd == -1`. |
| 9 | `src/flb_scheduler.c:672` | `flb_sched_timer_cb_create` | `mk_event_timeout_create` | `flb_pipefd_t fd` (`int`) | `event->priority = FLB_ENGINE_PRIORITY_CB_TIMER;` (L673) — **struct field write on subject** | `if (fd == -1)` (L674) | **MUST REFUSE (touches subject)** — mutates `event->priority` on `data` (`event`) before testing `fd == -1`. |
| 10 | `src/flb_scheduler.c:783` | `flb_sched_create` | `mk_event_timeout_create` | `flb_pipefd_t fd` (`int`) | `event->priority = FLB_ENGINE_PRIORITY_CB_SCHED;` (L785) — **struct field write on subject** | `if (fd == -1)` (L786) | **MUST REFUSE (touches subject)** — mutates `event->priority` on `data` (`event`) before testing `fd == -1`. |
| 11 | `src/aws/flb_aws_aggregation.c:172` | `flb_aws_aggregation_process_event` | `flb_aws_strftime_precision` | `size_t len` | `tmp_size = (tmp_buf_size - *tmp_buf_offset) - written;` (L177) — **disjoint arithmetic** | `if (len > 0 && ...)` (L178), `if (len == 0)` (L183) | **MUST REFUSE (ABI + real bug)** — (a) returns unsigned `size_t` (`usize`), outside `C04.13` signed `i32` ABI; (b) `char *out_buf;` (L135) is uninitialized and L186 calls `flb_free(out_buf)` on `len == 0` where `*out_buf` is unwritten (`src/aws/flb_aws_util.c:1332,1339,1372,1382`). |

### Audited Non-Conditional Control Sites (Not `quant variant` Candidates)

- **`src/flb_input_chunk.c:1186`** (`flb_input_chunk_has_overlimit_routes` → `flb_input_chunk_output_would_exceed_limit`, `route_overlimit`): intervening `flb_trace(..., available_space, ...)` (L1188–L1191) before `if (route_overlimit == FLB_TRUE)` (L1193). Callee body (`L1078–L1105`) writes `*available_space` unconditionally on every path (`remaining_space` or `0`), so it is an unconditional `resource_written(available_space)` rather than conditional; moreover, L1190 reads `available_space` before the branch, so any conditional model would rightly refuse.
- **`src/flb_input_chunk.c:3197`** (`input_chunk_append_raw` → `memrb_input_chunk_release_space`, `ret`): intervening metric update `if (dropped_chunks > 0 || dropped_bytes > 0)` (L3201–L3212) before `if (ret != 0)` (L3214). Callee body (`L3146–L3147`) writes `*dropped_bytes` and `*dropped_chunks` unconditionally on both `0` and `-1` (already modeled via unconditional `resource_written` in `providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_input_chunk.qv:135`).
- **`src/flb_engine.c:1747`** (`flb_engine_start` → `flb_task_get_route_status`, `route_status`): intervening `flb_task_release_lock(dispatch->task);` (L1749) before `if (route_status == FLB_TASK_ROUTE_DROPPED)` (L1750). Pure scalar query returning `size_t` (`usize`) with no custody, out-slot, or write semantics.

---

## 2. Ready-to-Use Inline `quant variant { ... };` Contract Snippets

Each snippet below uses an exact, pairwise-disjoint integer partition over the callee's return code and stays strictly fail-closed. Sites where intervening statements touch a sealed subject or violate ABI rules are explicitly called out.

### 2.1 `flb_hash_table_get` (Site #1 — `src/flb_input_chunk.c:2787`)

- **Existing provider:** `providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_hash_table.qv`
- **Semantics:** Returns entry index `>= 0` on hit (writing `*out_buf` as a derived pointer into `ht` and `*out_size`), or `-1` on miss (leaving both out-slots unwritten).
- **Site #1 note:** Intervening `pthread_mutex_unlock(&in->metrics_chunk_lock)` (L2789) is disjoint from `ic` and `out_size`, so Site #1 discharges cleanly once the `if/else if` join preserves the sealed witness into `if (id >= 0)` (L2800).

```qv
extern fn flb_hash_table_get(ht: ptr<mut, u8>,
                             key: ptr<const, u8>,
                             key_len: i32,
                             out_buf: ptr<mut, ptr<mut, u8>>,
                             out_size: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ht);
    ensures normal resource_borrowed(key);
    ensures normal resource_borrowed(key_len);
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_on_return(ge, 0, resource_written(out_buf));
    ensures normal resource_borrowed(out_size);
    ensures normal resource_on_return(ge, 0, resource_written(out_size));
    ensures normal resource_out_derived(out_buf, ht, nullable);
    ensures normal resource_return_none();
    quant variant {
        on_return(ge, 0) => Found(out_buf, out_size);
        on_return(lt, 0) => Missing;
    };
};
```

### 2.2 `open` (Site #2 — `src/flb_network.c:1866`)

- **Existing provider:** `providers/quirin-provider-libc/contracts/libc/unistd.qv:190`
- **Semantics:** Returns a fresh file descriptor `>= 0` on success, or `-1` on error (no descriptor acquired).
- **Site #2 note:** Intervening `flb_free(directory);` (L1867) frees the disjoint path buffer `directory` before `if (directory_fd == -1)` (L1868); completely disjoint from the returned descriptor witness.

```qv
extern fn open(file: ptr<const, u8>, oflag: i32) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(file);
    ensures normal resource_borrowed(oflag);
    ensures normal resource_return_owned(sentinel(-1));
    ensures normal resource_kind(return, descriptor);
    quant variant {
        on_return(ge, 0) => Opened(return);
        on_return(lt, 0) => Failed;
    };
};
```

### 2.3 `getaddrinfo` and `flb_net_getaddrinfo` (Site #3 — `src/flb_network.c:1392, 1397`)

- **Existing providers:** `providers/quirin-provider-libc/contracts/libc/socket.qv` (`getaddrinfo`), `providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_network.qv` (`flb_net_getaddrinfo`)
- **Semantics:** On `0`, populates `*res` with a non-null allocated `addrinfo` chain (freed by `freeaddrinfo` for `getaddrinfo`, or `flb_net_free_translated_addrinfo` for `flb_net_getaddrinfo`); on `!= 0`, leaves `*res` unwritten.
- **Site #3 note:** Both arms of `if (use_async_dns)` assign `ret` before `if (ret)` (L1400). Because the two callees return distinct allocator/deallocator families, a fail-closed consumer MUST refuse merging their witnesses unless the branch correlates `use_async_dns` with the matching release call (L1416–L1420).

```qv
extern fn getaddrinfo(node: ptr<const, u8>,
                      service: ptr<const, u8>,
                      hints: ptr<const, u8>,
                      res: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(node);
    ensures normal resource_borrowed(service);
    ensures normal resource_borrowed(hints);
    ensures normal resource_on_return(eq, 0, resource_out(res, nonnull));
    ensures normal resource_on_return(ne, 0, resource_borrowed(res));
    ensures normal resource_kind(res, addrinfo);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) => Resolved(res);
        on_return(ne, 0) => Failed;
    };
};

extern fn flb_net_getaddrinfo(node: ptr<const, u8>,
                              service: ptr<const, u8>,
                              hints: ptr<mut, u8>,
                              res: ptr<mut, ptr<mut, u8>>,
                              dns_mode_textual: ptr<mut, u8>,
                              timeout: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(node);
    ensures normal resource_borrowed(service);
    ensures normal resource_borrowed(hints);
    ensures normal resource_on_return(eq, 0, resource_out(res, nonnull));
    ensures normal resource_on_return(ne, 0, resource_borrowed(res));
    ensures normal resource_borrowed(dns_mode_textual);
    ensures normal resource_borrowed(timeout);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) => Resolved(res);
        on_return(ne, 0) => Failed;
    };
};
```

### 2.4 `mk_event_add` (Sites #4–#5 — `src/flb_network.c:605, 1037`)

- **Existing provider:** `providers/qcore-provider-libevent/contracts/monkey/event_loop.qv:110`
- **Semantics:** Returns `0` when `data` is registered/retained in `loop`, or `-1` on failure.
- **Sites #4–#5 fail-closed refusal:** Both sites write `->priority = ...` on the `data` (`struct mk_event`) subject *between* the call and the `if` test (`src/flb_network.c:611`, `L1039`). Under whole-subject alias protection (`§L09.1`), mutating the sealed subject `data` before unpacking the `quant variant` MUST remain refused (`Unknown`).

```qv
extern fn mk_event_add(loop: ptr<mut, u8>,
                       fd: i32,
                       type: i32,
                       mask: u32,
                       data: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(loop);
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(type);
    ensures normal resource_borrowed(mask);
    ensures normal resource_borrowed(data);
    ensures normal resource_retained_by(data, loop);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) => Registered(data);
        on_return(ne, 0) => Failed;
    };
};
```

### 2.5 `mk_event_timeout_create` (Sites #6–#10 — `src/flb_engine.c:336, 348`; `src/flb_scheduler.c:133, 672, 783`)

- **Existing provider:** `providers/qcore-provider-libevent/contracts/monkey/event_loop.qv:122`
- **Semantics:** Returns timer descriptor `>= 0` on success (retaining `data` in `loop` and binding `data->fd` to `#fresh(descriptor)`), or `-1` on failure (`data->fd` stale/kept).
- **Sites #6–#10 fail-closed refusal:** Every single one of these 5 sites writes `event->priority = ...` on the `data` (`event`) subject between the call and `if (... == -1)` (and Sites #6–#7 additionally store the return value into heap member `config->flush_fd` rather than an automatic local). All 5 sites MUST remain refused under whole-subject sealing until either the source moves `event->priority = ...` after the branch (or before the call) or field-disjoint sealing is formally proved.

```qv
extern fn mk_event_timeout_create(loop: ptr<mut, u8>,
                                  sec: i64,
                                  nsec: i64,
                                  data: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(loop);
    ensures normal resource_borrowed(sec);
    ensures normal resource_borrowed(nsec);
    ensures normal resource_borrowed(data);
    ensures normal resource_retained_by(data, loop);
    quant live #data: mk_event.fd |-> #fresh(descriptor) when #result != -1;
    quant live #data: mk_event.fd |-> {#stale(descriptor), #kept} when #result == -1;
    ensures normal resource_return_none();
    quant variant {
        on_return(ge, 0) => Armed(data);
        on_return(lt, 0) => Failed;
    };
};
```

### 2.6 `flb_aws_strftime_precision` (Site #11 — `src/aws/flb_aws_aggregation.c:172`) — **Refused / Unsigned ABI + Upstream Defect**

- **Callee definition:** `src/aws/flb_aws_util.c:1303–1389` (`size_t flb_aws_strftime_precision(char **out_buf, const char *time_format, struct flb_time *tms)`).
- **Why this MUST NOT be silently admitted under `C04.13` `i32`:**
  1. **Return type:** Returns unsigned `size_t` (`usize`), which `C04.13` invariant 4 rejects (signed integer status only).
  2. **Genuine caller defect caught by fail-closed modeling:** In `flb_aws_aggregation_process_event`, `char *out_buf;` (L135) is uninitialized. On `len == 0`, all failure exits of `flb_aws_strftime_precision` (`L1332, L1339, L1372, L1382`) return `0` without writing `*out_buf`, yet `src/aws/flb_aws_aggregation.c:186` executes `flb_free(out_buf);` — freeing an uninitialized stack pointer.
- **Proposed contract shape (gated on future unsigned-status support; fail-closed today):**

```qv
// NOTE: Requires unsigned-return extension to C04.13 (currently refused on usize).
extern fn flb_aws_strftime_precision(out_buf: ptr<mut, ptr<mut, u8>>,
                                     time_format: ptr<const, u8>,
                                     tms: ptr<mut, u8>) -> usize
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(gt, 0, resource_out(out_buf, nonnull));
    ensures normal resource_on_return(eq, 0, resource_borrowed(out_buf));
    ensures normal resource_borrowed(time_format);
    ensures normal resource_borrowed(tms);
    ensures normal resource_return_none();
    quant variant {
        on_return(gt, 0) => Formatted(out_buf);
        on_return(eq, 0) => Failed;
    };
};
```
