# Fail-Closed Blocker Diagnosis: Rules Needed & Blocked Contracts Inventory

This document diagnoses the three primary structural families causing fail-closed
`Unknown` verdicts and omitted contracts in QCore-C's Fluent Bit audits, specifies
the exact contract vocabulary, gateway rules, and Lean 4 proof obligations needed
to resolve each one **without weakening fail-closed invariants**, and lists the
concrete contracts currently blocked by each family.

> **Hard invariant:** Every rule below must preserve fail-closed semantics:
> unknown nullness, unknown allocation origin, unclosed callback/vtable sets, or
> unproven indirect aliasing must continue to refuse as `Unknown`.

---

## 1. Arena-Conditional Ownership

### 1.1 Diagnosis
CFL and Fluent Bit's `*_in` constructors take a nullable `struct cfl_arena *arena`
parameter whose runtime nullness selects the returned object's custody model:

- **`arena == NULL`**: allocates via `malloc`/`calloc`; caller owns a fresh heap
  object and must release it with the matching `*_destroy` / `free`.
- **`arena != NULL`**: carves memory from `arena` (`cfl_arena_alloc_*`); `arena`
  owns the allocation and `cfl_arena_destroy(arena)` reclaims it. Calling `free`
  or `*_destroy` on an arena-carved object is UB.

Under contract spec **§C04.4** ("no value-dependent parameter custody modes"), a
single declaration cannot state both arms. **§C04.5**
(`resource_literal_argument(arena, 0)`) can state the `NULL` arm, but in Fluent
Bit `src/` + `plugins/` **0 of 38** calls pass a literal `NULL` — every real call
passes a non-null arena pointer.

### 1.2 Rule Needed (`C04.24`: Parameter-Nullness-Dispatched Return Custody)
- **Contract syntax:**
  ```qcore
  ensures normal resource_return_arena_or_owned(arena, nullable);
  ```
  (Generalized form: `resource_on_param_nullness(param, nonnull => resource_return_borrowed_from(param, nullable), null => resource_return_owned(nullable))`.)
- **Gateway rule (strictly fail-closed):**
  1. Actual `arena` is structurally non-null (`&local`, known non-null local/formal, or dominated by `arena != NULL`): instantiate return as `resource_return_borrowed_from(arena, nullable)` (no caller `free` obligation; invalidated on `cfl_arena_destroy(arena)`).
  2. Actual `arena` is literal `0`/`NULL`: instantiate return as `resource_return_owned(nullable)` (caller owes matching destroy).
  3. Actual `arena` has unknown nullness: refuse as `Unknown` (`arena-nullness-undecided`).
- **Lean 4 proof obligation (`proof/QCore/ArenaConditionalReturn.lean`):**
  Prove soundness of the case split over `Option Addr`: `none` yields a fresh
  heap obligation, `some a` yields a region-borrowed handle tied to `a`'s
  lifetime, and `unknown` refuses without dropping any heap obligation.

### 1.3 Blocked Contracts Unlocked
| Crate | Module | Blocked Functions |
|---|---|---|
| `quirin-provider-cfl` | `cfl/cfl_array.qv` | `cfl_array_create_in` |
| `quirin-provider-cfl` | `cfl/cfl_kvlist.qv` | `cfl_kvlist_create_in` |
| `quirin-provider-cfl` | `cfl/cfl_variant.qv` | `cfl_variant_create_from_null_in`, `cfl_variant_create_from_bool_in`, `cfl_variant_create_from_double_in`, `cfl_variant_create_from_int64_in`, `cfl_variant_create_from_uint64_in`, `cfl_variant_create_from_string_in`, `cfl_variant_create_from_bytes_in` (also needs `referenced == 0` guard), `cfl_variant_create_from_kvlist_in` (also needs pointer-nullness handoff), `cfl_variant_create_from_array_in` |
| `quirin-provider-fluent-bit` | `fluent_bit/flb_mp.qv` | `mp_variant_to_cfl`, `mp_object_to_cfl_in` |

---

## 2. Refcount-Conditional & Runtime-Flag-Conditional Ownership / Release

This family splits into two distinct C idioms that share the same blocker shape
("whether `free(p)` runs depends on runtime object state").

### 2A. Origin-Dispatched Destructors (`dynamically_allocated` / `releasable` flags)

#### Diagnosis
Fluent Bit pairs dual constructors/initializers with a single destructor:
- `T_init(&local)` sets `obj->dynamically_allocated = FLB_FALSE` (or `releasable = FLB_FALSE`).
- `T_create()` heap-allocates and sets `obj->dynamically_allocated = FLB_TRUE`.
- `T_destroy(obj)` always tears down internal buffers, and calls `flb_free(obj)`
  **iff** `obj->dynamically_allocated` / `obj->releasable` is true.

Under **§C04.19.2**, `resource_released(obj, nullable)` refuses every stack
`&local` call, while `resource_borrowed(obj)` would silently leak every
`T_create()` handle.

#### Rule Needed (`C04.25`: Origin-Dispatched Destructor)
- **Contract syntax:**
  ```qcore
  ensures normal resource_released_if_heap(obj, nullable);
  ```
- **Gateway rule (strictly origin-tracked):**
  1. `obj` is a tracked heap-owned handle (from `*_create` / `malloc`): discharge heap custody (identical to `resource_released(obj, nullable)`).
  2. `obj` is a structurally non-heap address (`&local_var` or `&parent->embedded_field`, never heap-allocated): treat as in-place teardown (`resource_borrowed(obj)`).
  3. `obj` has unknown or merged (heap ⊔ stack) origin: refuse as `Unknown` (`release-origin-undecided`).
- **Lean 4 proof obligation (`proof/QCore/OriginDispatchedRelease.lean`):**
  Prove that heap-origin handles are always discharged (no leaks, no double-free)
  and stack/embedded addresses never forge or consume heap custody.

#### Blocked Contracts Unlocked
| Crate | Module | Blocked Functions |
|---|---|---|
| `quirin-provider-fluent-bit` | `fluent_bit/flb_log_event_decoder.qv` | `flb_log_event_decoder_destroy` (**7 hits**) |
| `quirin-provider-fluent-bit` | `fluent_bit/flb_log_event_encoder.qv` | `flb_log_event_encoder_destroy` (**3 hits**) |
| `quirin-provider-fluent-bit` | `fluent_bit/flb_http_common.qv` | `flb_http_stream_destroy` (**3 hits**) |
| `quirin-provider-fluent-bit` | `fluent_bit/flb_http_client.qv` | `flb_http_client_session_destroy` (**2 hits**) |
| `quirin-provider-fluent-bit` | `fluent_bit/flb_router.qv` | `flb_notification_cleanup` |

### 2B. Intrusive Reference-Counted Acquisition & Pool-Backed Drops

#### Diagnosis
**§C04.17** already provides `resource_return_kind(reference)` and
`resource_reference_dropped(p, nullable|nonnull)` (used in `quirin-provider-openssl`).
However, Fluent Bit's pool-backed records (`record_block_release`,
`flb_mp_chunk_cobj_record_destroy`) and librdkafka's atomic refcounts
(`rd_atomic32_add`, `rd_kafka_q_fwd_set0`) remain blocked because:
1. There is no `resource_reference_acquired(p)` clause to model incrementing an
   existing refcounted object's count when sharing ownership.
2. `flb_mp_chunk_cobj_record_destroy` branches on `record->storage_block != NULL`
   (refcount drop on pool block) vs `NULL` (direct `flb_free(record)`).

#### Rule Needed (`C04.17.2`: Intrusive Refcount Acquire & Pool-Backed Drop)
- **Contract syntax:**
  ```qcore
  ensures normal resource_reference_acquired(p);
  ```
  paired with existing `resource_reference_dropped(p, nullable|nonnull)` and
  `resource_return_kind(reference)`.
- **Lean 4 proof obligation (`proof/QCore/ReferenceCount.lean`):**
  Extend the reference-count state machine with `acquire : n ↦ n + 1` beside
  `drop : n + 1 ↦ n` (final release iff `n = 0`).

#### Blocked Contracts Unlocked
| Crate | Module | Blocked Functions |
|---|---|---|
| `quirin-provider-fluent-bit` | `fluent_bit/flb_mp.qv` | `record_block_release`, `flb_mp_chunk_cobj_record_destroy` |
| `qcore-provider-librdkafka` | `librdkafka/memory.qv` | `rd_atomic32_add`, `rd_kafka_q_fwd_set0`, `rd_kafka_replyq_make` |

---

## 3. Indirect Memory Access & Vtable / Callback Dispatch

### 3A. Gateway Indirect Memory Access (222 Sole-Blocker Unknowns)

#### Diagnosis
In [CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 4](../reports/archive/gateway-and-clang/cg10-indirect-access-sole-residuals-r4/README.md),
**222 Unknown functions** are blocked solely by
`indirect memory access is outside the resource projection`. The dominant shapes
are:
1. **Allocating out-parameter into a struct member (`&opts->description`, `&ciov->iov_base`)** — **13 functions** (`MEMBER-EFFECT-STORES`): `resource_out(buf, nullable)` currently only admits local automatic variable slots, refusing `&obj->field`.
2. **Owned constructor result stored into a struct member** — **6 functions**: storing an owned handle into `parent->field` requires field-level ownership transfer tied to `parent`'s destructor.
3. **Embedded container head initialization & element access** — **5 functions**: `mk_list_init(&obj->head)` (self-initialised intrusive list head) and `rd_list_elem`/`rd_list_find`.
4. **Non-escaping scalar indirect writes** — writes through typed scalar pointers (`*out = val` or `p->scalar_field = x`) where alias analysis currently refuses any indirect store.

#### Rules Needed
- **Gateway Rule `MEMBER-EFFECT-STORES` (Field-Slot Out-Parameters):**
  Admit `&obj->field` as an actual for `resource_out` / `resource_written` when:
  - `obj` is a tracked owned or borrowed struct pointer,
  - `field` is proven `NULL` or uninitialized prior to the call (no overwrite leak), and
  - custody transfers to `obj` (discharged by `obj`'s destructor) rather than leaking as an orphan local.
- **Gateway Rule `INTRUSIVE-LIST-HEAD-INIT`:**
  Admit `mk_list_init(&obj->head)` as an in-place initialization of an embedded
  `struct mk_list` field with zero custody transfer (requires `head` to be a
  direct member of `obj`, not an arbitrary pointer).
- **Lean 4 proof obligation (`proof/QCore/MemberSlotOutParam.lean`):**
  Prove no overwrite leak when `obj->field == NULL` prior to the call and
  preservation of container ownership invariants.

#### Blocked Contracts / Call Sites Unlocked
- `cmetrics`: `cmt_mpack_consume_string_tag` (5 call sites)
- `ctraces`: `ctr_mpack_consume_string_or_nil_tag` (5 call sites)
- `librdkafka`: `rd_kafka_gzip_compress`, `rd_kafka_lz4_compress`, `rd_kafka_snappy_compress_slice`, `rd_kafka_topic_partition_list_copy`, `rd_kafka_topic_partition_list_new`, `rd_kafka_topic_partition_copy`, `rd_list_elem`, `rd_list_find`, `rd_list_copy`
- `monkey`: `mk_list_init` (2 sole-blocker functions + dozens of multi-blocker callers)

### 3B. Vtable Dispatch, Nullable Destructor Callbacks & Nullable-Result Retention

#### Diagnosis
Three focused contract-vocabulary gaps block high-leverage core functions:
1. **Nullable-result retention (`C04.14.2`)**: `resource_retained_by(x, result)`
   currently requires `resource_return_owned(nonnull)`. Almost every C
   constructor in Fluent Bit and OpenSSL returns `NULL` on OOM while retaining
   borrowed pointers on the non-NULL return!
2. **Closed vtable-method dispatch (`C04.19.4`)**: `C04.19.3` models depth-1
   callback members (`obj->cb`) and opaque slots, but not `obj->vtable->method`
   where the vtable table is a closed compile-time set (e.g.,
   `flb_aws_provider_vtable`, plugin `cb_init`/`cb_exit`).
3. **Nullable destructor callback with fallback (`C04.19.1`)**:
   `resource_callback_invoked_or_default` forbids `supplied_owned`, blocking
   `raw_free ? raw_free(p) : flb_free(p)`.
4. **OpenSSL 3 EVP provider/method dispatch premise**: `EVP_PKEY_sign_init`,
   `EVP_DigestUpdate`, `EVP_DigestFinal_ex` invoke EVP digest/signature dispatch
   whose premise is distinct from `SSL`/`SSL_CTX` handshake slots
   (`UNSTATED_SLOTS_STATEMENT`).

#### Rules Needed
- **`C04.14.2` extension (Nullable-Result Retention):**
  Admit `resource_retained_by(x, result)` beside `resource_return_owned(nullable)`
  with semantics: `x` is retained by `result` **iff** `result != NULL`; on
  `result == NULL`, no retention occurs.
- **`C04.19.4` (Closed Vtable Dispatch):**
  `ensures normal resource_vtable_invoked(obj, vtable_field.method, ...);`
  discharged only when every concrete vtable instance in the closed audit scope
  has a verified contract for `method`; refuses fail-closed (`vtable-open`)
  otherwise.
- **`C04.19.1` extension:**
  Admit `supplied_owned` in `resource_callback_invoked_or_default` when the
  default action is an unconditional release of the same owned slot.
- **OpenSSL `Premise::EvpDispatch`:**
  Add a dedicated, source-audited OpenSSL 3.5.5 premise for EVP digest/pkey
  operation dispatch (`EVP_DigestUpdate`, `EVP_DigestFinal_ex`,
  `EVP_PKEY_sign_init`).

#### Blocked Contracts Unlocked
| Sub-rule | Crate | Blocked Functions |
|---|---|---|
| `C04.14.2` nullable-result retention | `quirin-provider-fluent-bit` | `flb_http_stream_create`, `create_http_client`, `flb_http_client_session_begin`, `flb_mp_chunk_cobj_create` |
| `C04.14.2` nullable-result retention | `quirin-provider-openssl` | `BIO_new_mem_buf` |
| `C04.19.4` closed vtable dispatch | `quirin-provider-fluent-bit` | `flb_signv4_ng_do`, `flb_signv4_do`, `flb_http_request_set_parameters_internal`, `flb_filter_init`, `flb_processor_destroy`, `flb_input_rate_gate_maybe_resume`, `flb_http_stub_response` |
| `C04.19.1` `supplied_owned` fallback | `quirin-provider-fluent-bit` | `flb_hs_buf_cleanup_locked`, `flb_hs_buf_set` |
| OpenSSL `EvpDispatch` premise | `quirin-provider-openssl` | `EVP_PKEY_sign_init`, `EVP_DigestUpdate`, `EVP_DigestFinal_ex` |

---

## 4. Recommended Implementation Order (Highest ROI / Lowest Risk First)

1. **`C04.14.2` nullable-result retention** — smallest spec + loader + Lean delta; immediately unlocks `create_http_client`, `flb_http_stream_create`, `flb_http_client_session_begin`, `flb_mp_chunk_cobj_create`, `BIO_new_mem_buf`.
2. **`C04.25` origin-dispatched destructor (`resource_released_if_heap`)** — unlocks `flb_log_event_decoder_destroy` (7 hits), `flb_log_event_encoder_destroy` (3 hits), `flb_http_stream_destroy` (3 hits), `flb_http_client_session_destroy` (2 hits).
3. **`C04.24` arena-conditional return (`resource_return_arena_or_owned`)** — unlocks all 11 CFL `*_in` constructors + `mp_variant_to_cfl` / `mp_object_to_cfl_in`.
4. **`MEMBER-EFFECT-STORES` + `INTRUSIVE-LIST-HEAD-INIT`** — unlocks 18+ of the 40 CG10 R4 sole-blocker indirect-access functions.
5. **`C04.17.2` intrusive refcount acquire** + **`C04.19.4` closed vtable dispatch** + **OpenSSL `EvpDispatch`**.
