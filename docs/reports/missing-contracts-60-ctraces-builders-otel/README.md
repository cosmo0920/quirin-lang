# MISSING-CONTRACTS-60-CTRACES-BUILDERS-OTEL

USER DECISION 2026-12-04 (work the queue five rows at a time; batch r133,
rows #57-#61). Queue row **#60** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Card R133-60. Base `035b4637c`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. This card adds one provider
contract module and changes no analyser code, rule or Lean.

## Increment

**MISSING-CONTRACTS-60-CTRACES-BUILDERS-OTEL** (USER DECISION 2026-12-04; batch r133, card R133-60; queue row #60; [report](../../reports/missing-contracts-60-ctraces-builders-otel/README.md)). One new `qcore-provider-ctraces` module, `ctraces/builders_otel.qv`, sits beside the crate's three landed modules (mirroring `lib/ctraces/src/`). It declares all ten row-60 candidates and one release in resource contract v1, each body read at `1a9b0d532`. `ctr_resource_span_create` and `ctr_scope_span_create` link the new node into the parent's list, which releases it, so each returns `resource_return_borrowed_from(parent, nullable)` (C04.3.4 rule 4, the landed `ctr_link_create` reading); `ctr_resource_span_get_resource` returns a member read of its argument the same way. `ctr_resource_span_set_schema_url` and `ctr_span_set_attribute_string` copy and borrow every formal. `ctr_scope_span_set_instrumentation_scope` stores `scope` into the scope span on every path: `resource_consumed(scope, nullable)`. `ctr_instrumentation_scope_create` takes `attr` only on a non-NULL result, a transfer conditioned on a pointer result that no v1 mode states, so it is declared only under `resource_literal_argument(attr, 0)` (1 of its 4 Fluent Bit call sites), with an owned nullable result released by the newly declared `ctr_instrumentation_scope_destroy` (`nonnull`). `ctr_id_create_random` and `ctr_encode_opentelemetry_create` return owned nullable results, released by the landed `ctr_id_destroy` and by `ctr_encode_opentelemetry_destroy` (`nullable`). Call sites re-measured at `1a9b0d532`: the queue's 43 calls in 8 files. The eleven entries were pinned with `--function`: 56 pinned (45 before), 0 flexible, additions only. `contracts.py sync` and `check` exit 0. All eleven are in force at `046accf6` and `6d12f29c` through the `1a9b0d532` identity. At `66910c10`, five were pinned with `--function` after reading their bodies there, and two are revision-specific omissions: `ctr_resource_span_create` (it links the node before creating its resource and frees it on that failure while it is still linked) and `ctr_encode_opentelemetry_create` (the request is not NULL-checked and the error paths differ). This card measured nothing (the integrator measures the batch once) and claims no moved row. Prediction `route system` / `none`.

## Declarations

All in `providers/qcore-provider-ctraces/contracts/ctraces/builders_otel.qv`,
mirroring `lib/ctraces/src/` (the directory of the crate's three landed
modules). Bodies at `1a9b0d532`, in `lib/ctraces/src/`:

| Function | Body | Parameters | Result |
|---|---|---|---|
| `ctr_resource_span_create` | `ctr_resource.c:94-123` | `ctx` borrowed | `resource_return_borrowed_from(ctx, nullable)` |
| `ctr_scope_span_create` | `ctr_scope.c:22-40` | `resource_span` borrowed | `resource_return_borrowed_from(resource_span, nullable)` |
| `ctr_resource_span_get_resource` | `ctr_resource.c:125-128` | `resource_span` borrowed | `resource_return_borrowed_from(resource_span, nullable)` |
| `ctr_resource_span_set_schema_url` | `ctr_resource.c:131-150` | all borrowed | none (`int`) |
| `ctr_span_set_attribute_string` | `ctr_span.c:231-234` | all borrowed | none (`int`) |
| `ctr_scope_span_set_instrumentation_scope` | `ctr_scope.c:89-99` | `scope_span` borrowed; `resource_consumed(scope, nullable)` | none (`void`) |
| `ctr_instrumentation_scope_create` | `ctr_scope.c:101-133` | `requires resource_literal_argument(attr, 0)`; all borrowed | `resource_return_owned(nullable)` |
| `ctr_instrumentation_scope_destroy` | `ctr_scope.c:135-150` | `resource_released(ins_scope, nonnull)` | none (`void`) |
| `ctr_id_create_random` | `ctr_id.c:23-49` | `size` borrowed | `resource_return_owned(nullable)` |
| `ctr_encode_opentelemetry_create` | `ctr_encode_opentelemetry.c:1454-1481` | `ctr` borrowed | `resource_return_owned(nullable)` |
| `ctr_encode_opentelemetry_destroy` | `ctr_encode_opentelemetry.c:1483-1486` | `resource_released(text, nullable)` | none (`void`) |

- **Builders that link a child into the parent.** Both creators return NULL
  on a NULL parent or a failed allocation (the half-built resource span is
  freed), and otherwise link the new node's `_head` into the parent's list
  (`ctr_resource.c:120`, `ctr_scope.c:36`). The parent releases it:
  `ctr_destroy` walks `resource_spans`, `ctr_resource_span_destroy` walks
  `scope_spans`. The caller owes nothing, which is C04.3.4 rule 4 (a child
  created into and owned by its parent) and the landed reading of
  `ctr_link_create` and `ctr_span_event_add_ts` in this crate. Rule 12y ends
  the borrow at any later call or store naming the parent, so a builder
  chain that touches the parent again is refused (`interior-borrow-ended`),
  never accused. Neither body returns a member read of its parent, so in its
  own unit rule 13a withdraws the declaration, as for the two landed
  siblings.
- **Getter.** `ctr_resource_span_get_resource` returns
  `resource_span->resource` with no NULL guard: a member read, which rule
  13a accepts in its own unit.
- **Copying setters.** `ctr_resource_span_set_schema_url` returns -1 on a
  NULL argument, copies `url` with `cfl_sds_create` and replaces the span's
  own previous copy. `ctr_span_set_attribute_string` forwards to the landed
  copying setter `ctr_attributes_set_string`.
- **Instrumentation scope.** `ctr_scope_span_set_instrumentation_scope`
  stores `scope` into the scope span on every path (destroying a different
  previous scope first; a no-op when it is already the span's), and
  `ctr_scope_span_destroy` releases it (`ctr_scope.c:49-51`): `scope` is
  consumed. NULL clears the slot and transfers nothing, hence `nullable`.
  `ctr_instrumentation_scope_create` copies `name` and `version`, and takes
  `attr` (`ins_scope->attr = attr`, `:130`) only on the non-NULL result. On
  every NULL return `attr` stays the caller's. C04.13 dispositions need a
  signed integer status, so no v1 mode states a transfer conditioned on a
  pointer result. The declaration is therefore bound by
  `resource_literal_argument(attr, 0)` (C04.5): at a call passing a null
  pointer constant nothing is transferred, and every other call site sees no
  contract. Its owned result needs a declared release, so
  `ctr_instrumentation_scope_destroy` is declared too. It has no NULL guard
  and frees `ins_scope` on every path (`nonnull`).
- **Random IDs.** `ctr_id_create_random` fills a scratch buffer from
  `ctr_random_get` (`ctr_random.c:45-101`; the `/dev/urandom` descriptor is
  closed on every path), copies it into a fresh ID with the landed
  `ctr_id_create`, frees the scratch buffer and returns the ID or NULL. The
  landed `ctr_id_destroy` releases it.
- **OpenTelemetry encoder.** `ctr_encode_opentelemetry_create` builds a
  temporary protobuf request whose string and ID fields alias `ctr`'s
  objects. The request's destructors (`:1231-1440`) only clear those fields
  and free the `strdup`ed keys and the request's own arrays, so `ctr` is
  read, never modified or released. The packed bytes go into a fresh
  `cfl_sds_create_size` buffer, returned owned or NULL.
  `ctr_encode_opentelemetry_destroy` is `cfl_sds_destroy(text)`, NULL-tolerant
  (quirin-provider-cfl `sds_lifetime.qv`).

The module header cites these facts by line and lists what it does not claim.

## Omissions

None of the ten candidates is omitted. One is declared only in part:

| Function | Covered | Not covered, and why (fail-closed) |
|---|---|---|
| `ctr_instrumentation_scope_create` | call sites passing a null pointer constant at `attr` (`plugins/in_event_type/event_type.c:265`, and `lib/ctraces/src/ctr_decode_msgpack.c:159`) | the three sites passing a variable `attr` (`src/opentelemetry/flb_opentelemetry_traces.c:104`, `plugins/processor_sampling/sampling_tail.c:443`, `:642`): `attr` is taken only on a non-NULL result. Follow-up `CTR-POINTER-RESULT-CONDITIONED-TRANSFER`. |

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt) (comment lines
excluded); every figure matches the queue's.

| Function | Calls/files | Units |
|---|---|---|
| `ctr_encode_opentelemetry_destroy` | 5/4 | `flb_opentelemetry_otlp_proto.c`, `fts_traces.c`, `vivo_otlp.c`, `out_opentelemetry/opentelemetry.c` |
| `ctr_resource_span_set_schema_url` | 5/3 | `flb_opentelemetry_traces.c`, `event_type.c`, `sampling_tail.c` |
| `ctr_scope_span_create` | 5/3 | same |
| `ctr_encode_opentelemetry_create` | 4/4 | as for `_destroy` |
| `ctr_instrumentation_scope_create` | 4/3 | `flb_opentelemetry_traces.c`, `event_type.c`, `sampling_tail.c` |
| `ctr_resource_span_create` | 4/3 | same |
| `ctr_resource_span_get_resource` | 4/3 | same |
| `ctr_scope_span_set_instrumentation_scope` | 4/3 | same |
| `ctr_span_set_attribute_string` | 4/2 | `event_type.c`, `cm_traces.c` |
| `ctr_id_create_random` | 4/1 | `event_type.c` |
| `ctr_instrumentation_scope_destroy` (added release) | 0/0 | called 3 times inside `lib/ctraces/src` |

All eleven are external functions defined in `lib/ctraces/src/` with
prototypes in `include/ctraces/`. Before this card none was declared in
resource v1 (no `extern fn` under `providers/`). `resource_mpack_core.qv`
(r129, row #45) listed `ctr_instrumentation_scope_create` as omitted for the
conditional `attr` transfer. This card declares it only where the
transfer cannot occur, and leaves that landed note unchanged.

[scripts/unit_refs.sh](scripts/unit_refs.sh) writes
[run/probe-unit-refs.txt](run/probe-unit-refs.txt). None of the r128
lifecycle-census units and none of the r129 system units calls a candidate.

## Measurement

The prediction is in [PREDICTION.md](PREDICTION.md) (`route system` /
`none`), committed in `4015485c1` before the semantic commit
`72a3a9a91`. The system route reads no call of a declared function. On a
route that analyses the calling units, a row whose only uncontracted leaves
are these calls could move Unknown -> Safe (most likely the encoder
create/destroy pairs in `fts_traces.c`, `vivo_otlp.c` and
`out_opentelemetry/opentelemetry.c`). The builder chains keep blockers:
rule 12y ends a borrowed span at the next call naming its parent, and three
of the four `ctr_instrumentation_scope_create` sites stay uncontracted.

**Not measured by this card.** Per the batch brief, the integrator measures
the batch once. No moved row is claimed.

## Pin and provider checks

- `python3 providers/contracts.py sync` before the pin exited 1 and asked for
  the pin, as designed (the eleven names "not in the lock").
- `quirin-audit pin --source-root <1a9b0d532> --crate qcore-provider-ctraces`
  with `--function` for the eleven new names only: exit 0, 56 pinned (45
  before), 0 flexible. The lock diff is 319 added lines and no removed ones.
- `contracts.py sync`, then `check`: exit 0 / 0. `contract-inventory.lock`
  lists `ctraces/builders_otel.qv` with 11 declarations and 41 clauses
  (3, 3, 3, 4, 5, 4, 7, 3, 3, 3, 3 in declaration order), all in the
  `functions` table; the crate now has 4 files, 56 declarations and 232
  clauses. `contract-load-path.json` gained the module. `contract-views.lock`
  is unchanged (no `#view_of`, so `views --check` was not run).
- `contracts.json` (the crate's module list) and
  `cycle19-resource-contracts.json` (end of the ctraces group) gained the
  module by hand.
- No host path appears in the changed files under `providers/`.

### Live routes' revisions (USER DECISION 2026-12-05)

`quirin-audit pin --source-root <tree> --check --crate qcore-provider-ctraces`
(read only), after the pins below:

| Revision | Crate summary | This card's eleven declarations |
|---|---|---|
| `66910c10` | exit 1: 31 recorded, 20 in force through another revision, 5 not in force, 0 stale | 5 pinned there with `--function`; 4 in force through the `1a9b0d532` identity; 2 not in force (revision-specific omissions below) |
| `046accf6` | exit 1: 20 recorded, 36 in force through another revision, 0 not in force, 0 stale | all 11 in force through the `1a9b0d532` identity |
| `6d12f29c` | exit 1: 0 recorded, 56 in force through another revision, 0 not in force, 0 stale | all 11 in force through the `1a9b0d532` identity |

At `66910c10`, the first check listed 7 of the 11 as not in force
(source-changed). Each body was read there:

- **Pinned at `66910c10`** (`--function`, exit 0, 56 pinned, five new
  identities, no other entry changed). Custody is unchanged:
  - `ctr_scope_span_create` has no NULL guard (the parent is dereferenced) but
    links the node the same way.
  - `ctr_resource_span_set_schema_url` destroys the old URL before copying
    (a failure leaves the field NULL, not dangling) and has no NULL guard;
    `url` is still copied.
  - `ctr_scope_span_set_instrumentation_scope` always destroys a non-NULL
    current scope and then stores `scope`. A caller meeting the `consumed`
    precondition owns `scope`, which therefore is not the span's current
    scope, so `scope` is held by the span afterwards as at `1a9b0d532`.
  - `ctr_instrumentation_scope_create` does not check the name/version
    copies but still returns a fresh object and stores `attr`
    unconditionally on it.
  - `ctr_id_create_random` tests `ret < 0` instead of `ret != size`.
- **Revision-specific omissions at `66910c10`** (not pinned; not in force
  there):
  - `ctr_resource_span_create` (`ctr_resource.c:93-115` there) links the node
    into `ctx->resource_spans` before creating the resource, and on that
    failure frees the node while it is still linked. `ctx` is left holding a
    freed node, so `resource_borrowed(ctx)` would hide a corruption of the
    parent.
  - `ctr_encode_opentelemetry_create` (`ctr_encode_opentelemetry.c:1321-1341`
    there) passes the request to `__get_packed_size` without a NULL test,
    and the request builder's error paths differ substantially (for
    example `destroy_scope_spans(scope_spans, scope_span_index - 1)`). They
    were not re-audited for frees of `ctr`-aliased fields.

The three other entries not in force at `66910c10` (`ctr_attributes_destroy`,
`ctr_id_destroy`, `ctr_span_destroy`) are the landed ones r128-r132 already
record. `ctr_id_create_random`'s release, `ctr_id_destroy`, is one of them,
so at `66910c10` a random ID's release is uncontracted and the pair cannot
discharge there (fail-closed). Logs: `private/r133-60/pin-1a9b.log`,
`pin-66910c10.log`, `check-{66910c10,046accf6,6d12f29c}.log`.

## Files likely to conflict

- `cycle19-resource-contracts.json`: one line after
  `ctraces/resource_mpack_core.qv`. The other r133 cards append to their
  own crates' groups.
- `providers/contract-load-path.json`: regenerate with `contracts.py sync`.
- `docs/reports/INDEX.md`: regenerate.
- The row #60 line of `missing-contracts-queue.md`.

No other r133 card touches `qcore-provider-ctraces`.

## Follow-ups

- **`CTR-POINTER-RESULT-CONDITIONED-TRANSFER`** (vocabulary). This covers a
  parameter taken only when a pointer result is non-NULL: a C04.13-style
  disposition keyed on result nullness (`resource_on_null_return`, or
  `resource_return_owned_unless`-like arms for a parameter).
  `ctr_instrumentation_scope_create`'s `attr` at
  `src/opentelemetry/flb_opentelemetry_traces.c:104` and
  `plugins/processor_sampling/sampling_tail.c:443`, `:642` would be covered,
  as would any constructor that adopts an argument only on success.
- **Stale note.** `resource_mpack_core.qv` lists
  `ctr_instrumentation_scope_create` as omitted. It is now declared on its
  literal-NULL arm in `builders_otel.qv`. The landed module is left
  unchanged.
- **`66910c10` encoder.** `ctr_encode_opentelemetry_create` could be
  reviewed at `66910c10` in full (its request builder's error paths) and
  pinned there if no `ctr`-owned field is freed.

## Gate

Every command ran through `private/toolchain/env.sh`, and builds ran under
`scripts/gate_slot.py`. Logs are in the worktree's `private/r133-60/` and
`private/gate/`.

**USER DECISION 2026-12-09:** row cards do not run the scoped gate; they run
the provider and `quirin-audit` checks and the crate's tests, and the full
gate runs once on the merged r133 tip. The scoped gate below was started on
`72a3a9a91` and stopped at that decision, by its captured PIDs, while
`provider-test` was waiting for its slot.

| Step | Exit | Counts |
|---|---|---|
| `cargo build --release --locked -p qcore-audit` (build slot) | 0 | |
| `providers/contracts.py sync` (before the pin) | 1 | asks for the pin, as designed |
| `quirin-audit pin ... --crate qcore-provider-ctraces --function` ×11 (`1a9b0d532`) | 0 | 56 pinned, 0 flexible; +11, no entry changed |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` (before the `66910c10` pin) | 1 / 1 / 1 | 7 of the 11 not in force at `66910c10`; all 11 in force at the other two |
| `quirin-audit pin ... --function` ×5 (`66910c10`) | 0 | 56 pinned; five new identities |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` (final) | 1 / 1 / 1 | see the live-revision table; only "not recorded" lines and known or recorded omissions |
| `providers/contracts.py sync` / `check` (final, on the committed provider tree) | 0 / 0 | ctraces 4 files, 56 declarations, 232 clauses |
| `cargo test --manifest-path providers/Cargo.toml -p qcore-provider-ctraces --locked --offline` | 0 | 1 passed, 0 failed |
| `scripts/gate_scope.py --base 035b4637c` (scoped; on `72a3a9a91`) | stopped (143) | finished steps, all exit 0: submodules, fmt, Clippy (5 scoped targets), `rust-suite` 280 units, 3,561 passed, 0 failed, 10 ignored (788 s run), both reevaluation probes, Python 861 tests OK, provider package build, verify-all (5 packages) and verify `qcore.libevent`. Not run: provider workspace tests, provider fmt, provider Clippy |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | would write `docs/development/increments/wave-48-part13.md` |
| `build_docs_index.py`, `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 / 0 | the index changed (committed); the generators changed nothing |

No `#view_of`, so `quirin-audit views --check` was not required. No Rust
code or test fixture changed (only `contracts.json`, a data manifest), so
Windows-target Clippy and the LLP64 scan have no input. There is no Lean
change.
