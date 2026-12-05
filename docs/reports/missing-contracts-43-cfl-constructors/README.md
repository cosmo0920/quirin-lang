# MISSING-CONTRACTS-43-CFL-CONSTRUCTORS

USER DECISION 2026-12-04: work the remaining queue rows five at a time (this
is batch r129). This card is queue row **#43** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
The base is `10716d0c9` and the contracts are pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. The card changes one provider
contract module only: no analyser code, no rule and no Lean.

## Increment

**MISSING-CONTRACTS-43-CFL-CONSTRUCTORS** (USER DECISION 2026-12-04; queue row #43; [report](../../reports/missing-contracts-43-cfl-constructors/README.md)). The new provider module `quirin-provider-cfl:cfl/cfl_constructors.qv` is flat, because every candidate is defined directly in `lib/cfl/src/`. It declares four of the ten row-43 candidates in resource contract v1, each against the bundled CFL body at `1a9b0d532`. `cfl_array_resizable` borrows `array` and `v`, and `cfl_sds_alloc` borrows `s`; neither allocates, frees or stores anything. `cfl_variant_create_from_null` returns an owned nullable heap variant, released by the already declared `cfl_variant_destroy`, which frees it with `free` because its `arena` is NULL. `cfl_object_create` returns an owned nullable heap object, released by the already declared, unconditional `cfl_object_destroy`. Six arena-taking constructors are omitted fail-closed for conditional ownership: `cfl_variant_create_from_bytes_in`, `cfl_kvlist_create_in`, `cfl_variant_create_from_null_in`, `cfl_variant_create_from_bool_in`, `cfl_variant_create_from_double_in` and `cfl_array_create_in`. With a NULL `arena` each returns a caller-owned `malloc`/`calloc` object; otherwise it returns memory carved from the arena, which keeps it until `cfl_arena_destroy`. One custody mode cannot cover both arms, and `_bytes_in` also stores the caller's `value` when `referenced` is non-zero. A `resource_literal_argument(arena, 0)` arm would be sound, but it would match 0 of the 38 call sites in `src/` and `plugins/`, so it is not declared. Call sites were re-measured at `1a9b0d532`: 9/8, 9/6, 8/6, 7/5, 7/4, 7/6, 6/5, 6/5, 6/5, 6/4; none is a macro or static inline. The crate was pinned with 0 flexible (58 pinned, 4 added, insertions only), and the four declarations are in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity. `contracts.py sync`/`check` exit 0. The prediction rests on the probe: no fluent-bit-system row moves, because no system unit calls a candidate. This card does not run the system route or opt-in current; the integrator measures the batch.

## Declarations

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `cfl_array_resizable` | `lib/cfl/src/cfl_array.c:122-134` | `array`, `v` (`i32`) borrowed | none |
| `cfl_variant_create_from_null` | `lib/cfl/src/cfl_variant.c:342-352`, `:405-418` | none (`()`) | `resource_return_owned(nullable)`, released by `cfl_variant_destroy` (`cfl/sds_lifetime.qv`) |
| `cfl_sds_alloc` | `lib/cfl/src/cfl_sds.c:133-140` | `s` borrowed | none (`usize`) |
| `cfl_object_create` | `lib/cfl/src/cfl_object.c:32-45` | none (`()`) | `resource_return_owned(nullable)`, released by `cfl_object_destroy` (`cfl/resource_object.qv`) |

The audit settles the brief's question about the owned results:

- **`cfl_variant_create_from_null`.** It calls `cfl_variant_create`, which
  `calloc`s the variant, returns NULL on failure (`cfl_errno` is the empty
  macro, `cfl_log.h:34`) and sets `arena = NULL` (`:415`). The release
  `cfl_variant_destroy` (`:615-637`) reaches `variant_instance_release`
  (`:26-39`), whose `arena == NULL` arm is `free(instance)`. A NULL-typed
  variant owns no payload, so the release is unconditional for every
  non-NULL result.
- **`cfl_object_create`.** It `calloc`s the object, and on success it sets
  `type = CFL_OBJECT_NONE` and leaves `variant` NULL. The release
  `cfl_object_destroy` (`cfl_object.c:159-170`) frees `o` after its NULL
  guard on every path.
- **The two borrowers.** `cfl_sds_alloc` reads the header's `alloc` field
  and is a real function. The header's `static inline cfl_sds_len_set`
  calls it, and `cfl/sds_lifetime.qv` noted it as undeclared.
  `cfl_array_resizable` writes one field of `array`.
- **Header prototypes.** Both constructors are spelled `()` in the headers.
  A declaration with no parameters is the one the loader admits against an
  unspecified list (LOADER-ABI, the `cfl_kvlist_create` precedent).

The module header cites each fact by file and line. Its NOT CLAIMED list
covers: liveness of the borrowed pointers; the values of `v` and of the
returned integers; the contents of the returned objects; `errno`; the
arena-backed custody of the omitted constructors; and the Windows bodies.

**Module placement.** The row named `cfl/resource_object.qv` (an existing
module) or `cfl/resource_arena_alloc.qv`. Under the brief's rule (one new
module per source directory, with its base name taken from the card), the
new module is `cfl/cfl_constructors.qv`. Existing modules are not moved or
extended.

## Omissions

| Function | Body | Reason |
|---|---|---|
| `cfl_array_create_in` | `lib/cfl/src/cfl_array.c:34-86` | `arena == NULL`: the struct is `malloc`ed and the entries `calloc`ed (`:48-49`, `:63-64`). The caller owns both, and `cfl_array_destroy` frees them because `array->arena == NULL` (`:113-119`). Otherwise both come from `cfl_arena_alloc_object` / `cfl_arena_calloc_object` (`:52`, `:67`), and `cfl_array_destroy` frees neither: the arena keeps them. Custody depends on the value of `arena` (conditional ownership). |
| `cfl_kvlist_create_in` | `lib/cfl/src/cfl_kvlist.c:94-116` | The same split: `malloc` (`:98-99`) or `cfl_arena_alloc_object` (`:101`), with `list->arena = arena` (`:113`). |
| `cfl_variant_create_from_null_in`, `_bool_in`, `_double_in` | `lib/cfl/src/cfl_variant.c:549-558`, `:497-508`, `:536-547` | Each goes through `cfl_variant_create_in` (`:420-435`). With a NULL `arena` that is the heap `cfl_variant_create`. Otherwise it is `cfl_arena_alloc_variant` (`:428`), and `cfl_variant_destroy` only returns that block to the arena's free list (`cfl_arena_free_variant`, `cfl_arena.c:775-779`). |
| `cfl_variant_create_from_bytes_in` | `lib/cfl/src/cfl_variant.c:484-495`, `:437-473` | The same arena split. In addition, when `referenced` is non-zero the variant stores the caller's `value` (`:453-455`); otherwise it copies it with `cfl_sds_create_len_in(arena, ...)` (`:462`). That makes two value-dependent custody facts. |

The contract spec rules out one declaration covering both arms (C04.4:
"no value-dependent parameter custody modes"). The literal-argument premise
(C04.5) could state the heap arm only, at call sites whose `arena` argument
is a null pointer constant. The probe found none: 0 of the 38 calls to these
six functions in Fluent Bit `src/` and `plugins/` pass a literal NULL. The
only literal-NULL callers in the tree are the CFL wrappers
`cfl_array_create` and `cfl_kvlist_create`, which are already declared
(`cfl/sds_lifetime.qv`). A premise-restricted declaration would therefore
cover no call site, so it is not added. The arena arm would need a mode
saying "interior of `arena` when `arena` is non-NULL", which v1 cannot state
(see Follow-ups). Unlike these six, `cfl_arena_calloc`, declared
`resource_return_interior(arena, nullable)`, has no heap arm: a NULL
`arena` returns NULL (`cfl_arena.c:424-426`).

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt). Figures are calls/files
in Fluent Bit `src/` and `plugins/`, with the queue's `046accf6` figures in
parentheses:

| Function | `1a9b0d532` | `046accf6` |
|---|---|---|
| `cfl_array_resizable` | 9/8 | 9/8 |
| `cfl_variant_create_from_null` | 9/6 | 9/6 |
| `cfl_sds_alloc` | 8/6 | 8/6 |
| `cfl_variant_create_from_bytes_in` | 7/5 | 7/5 |
| `cfl_kvlist_create_in` | 7/4 | 7/4 |
| `cfl_object_create` | 7/6 | 7/6 |
| `cfl_variant_create_from_null_in` | 6/5 | 6/5 |
| `cfl_variant_create_from_bool_in` | 6/5 | 6/5 |
| `cfl_variant_create_from_double_in` | 6/5 | 6/5 |
| `cfl_array_create_in` | 6/4 | 6/4 |

None of the six `*_in` calls passes a literal NULL arena. Each candidate has
exactly one definition in `lib/cfl/src/` and a plain prototype in
`lib/cfl/include/cfl/`, so none is a macro or static inline. None was
already declared under `providers/*/contracts`.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`).
It was committed (`145102b89`) before the semantic commit (`0eee0e386`).
[scripts/system_refs.sh](scripts/system_refs.sh) writes
[run/probe-system-refs.txt](run/probe-system-refs.txt), which shows that
none of the eight fluent-bit-system units calls a candidate.

**Not measured by this card.** Per the batch brief, this card does not run
the fluent-bit-system route, opt-in current or the full-route audits; the
integrator measures the batch once. Pinned routes (`quirin-audit measure
--declared`) cannot run on this host. No moved row and no Unknown -> Safe
move is claimed.

On opt-in current, a move could appear in a caller row blocked only by one
of the four declared calls. The calling units are listed in the probe:
`config_format/`, `opentelemetry/`, `flb_mp.c`, the HTTP client, server and
common units, and the `processor_*`, `in_*` plugin units. The two owned
results can also expose a new leak candidate in a caller that drops one
without releasing it or handing it to a declared consumer.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-cfl`: exit 0, 58 pinned, 0 flexible (54 before). The four
  new entries were added, and the `contracts.lock` diff is insertions only
  (116 lines).
- The first pin attempt, before `contracts.py sync`, refused with `QI014`
  (load path unaware of the new module). The first sync exited 1 and asked
  for the pin, as designed. After the pin, `python3 providers/contracts.py
  sync` exited 0, and `check` exited 0 (see Gate).
  `contract-inventory.lock` records module `cfl/cfl_constructors.qv` with 4
  declarations and 11 clauses.
- Live routes' revisions (USER DECISION 2026-12-05, "Pin at audited
  revisions"). `quirin-audit pin --source-root <tree> --check --crate
  quirin-provider-cfl` (read only) gave:

  | Revision | Route | This card's 4 declarations | Crate-wide line |
  |---|---|---|---|
  | `66910c10` | corpus / twelve-home | 4 in force through the `1a9b0d532` identity, 0 not in force | 42 recorded, 16 in force via another revision, 0 not in force, 0 stale |
  | `046accf6` | system | 4 in force through the `1a9b0d532` identity, 0 not in force | 44 recorded, 14 via another, 0 not in force, 0 stale |
  | `6d12f29c` | slice | 4 in force through the `1a9b0d532` identity, 0 not in force | 0 recorded, 58 via another, 0 not in force, 0 stale |

  Each check exits 1 with 0 not-in-force and 0 stale entries; the only
  entries reported are "revision not recorded" lines for identities in
  force through another revision. No `--function` pin was needed, and this
  step leaves the lock unchanged. Logs:
  `private/mc43/check-{66910c10,046accf6,6d12f29c}.log`.
- The module was registered by hand in the module commit, in two places:
  `providers/quirin-provider-cfl/src/lib.rs` (`CONTRACTS`, sorted), and
  `cycle19-resource-contracts.json` (in the cfl group, after
  `sds_lifetime.qv`).
- No host path was written under `providers/`.

## Files likely to conflict

The R129-46 projection card may also touch the cfl crate. If so, these
files take one insertion each:

- `providers/quirin-provider-cfl/contracts.lock` and
  `contract-inventory.lock`: resolve by re-running pin and sync, or by the
  union of `pinned` entries.
- `providers/quirin-provider-cfl/src/lib.rs` and
  `cycle19-resource-contracts.json`: keep every card's line.
- `providers/contract-load-path.json`.
- `docs/reports/INDEX.md`: regenerate.
- The row #43 line of `missing-contracts-queue.md`.

## Follow-ups

- **Arena-arm custody.** The six `*_in` constructors stay uncontracted
  until the vocabulary can state custody that depends on whether a pointer
  argument is NULL: owned when `arena` is NULL, interior of `arena`
  otherwise. Their 38 call sites keep the call `Unknown`. A
  `resource_literal_argument(arena, 0)` arm is sound now and can be added
  if a literal-NULL caller appears.
- **`cfl_variant_destroy` and arena variants.** The declared
  `resource_released(instance, nullable)` is right for heap variants. For
  an arena variant (only reachable through the undeclared `*_in`
  constructors, or as a child), it only returns the block to the arena's
  free list. That is consistent while the `*_in` constructors stay
  undeclared. Recorded for whoever declares the arena arm, not as a defect
  of the landed declaration.

## Gate

Every command ran through `private/toolchain/env.sh`, and builds ran under
`scripts/gate_slot.py`. Logs are under the worktree's `private/mc43/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 10716d0c9` (scoped; head `0eee0e386` plus the uncommitted queue row; the records commit `02998aa66` landed while it ran) | 1 | 17 steps. **Passed:** fmt and Clippy (root) 0; probes 0; provider packages built and verified; provider workspace tests 190 passed, 0 failed, 1 ignored (7,958 s); provider fmt and Clippy 0. **Failed:** rust-suite (279 units, 3,538 passed, **2 failed**, 10 ignored, 856 s) and Python (861 tests, **1 error**) |
| Rerun of the two failed rust-suite units with the gate's link config (`cargo test $(test_link_config) -p qcore-audit --test cycle19_current_command --test rule_switch_entry_points`, rust-suite slot) | 0 | 1 + 4 passed, 0 failed |
| Rerun of the Python suite (`python3 -m unittest discover -s scripts/tests`) | 0 | 861 tests OK |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-cfl --locked --offline` | 0 | 2 passed (doc-tests 0) |
| `providers/contracts.py sync` / `check` (after the pin) | 0 / 0 | |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | this card's 4 in force at each; 0 not in force, 0 stale crate-wide |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | 10 index files written |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | no file changed |

**What the three gate failures were.** All three come from this card's own
concurrent jobs or from host timing, not from the contract change:

- `rule_switch_entry_points::every_unrecorded_builtin_refuses_a_switch_list_and_a_recording_one_starts`
  failed because `target/debug/quirin-audit` could not load
  `libqcore_audit-….so` (exit 127). The binary was rebuilt under the suite
  while it ran: the card started `providers/contracts.py check` and the
  crate test during the gate's rust-suite step, and `contracts.py check`
  builds root-workspace executables in the same `target/`.
- `cycle19_current_command::current_cycle19_route_accepts_a_new_revision_and_replaces_old_checked_sidecars`
  failed its comparison of the sequential and four-thread reports. Its two
  `quirin-audit` runs straddled the same rebuild.
- The Python error was in
  `test_gate_slot_queue.Stale.test_a_restarted_waiter_goes_to_the_back_and_the_counter_survives`,
  a timing test of the shared slot queue. Rerun alone it passed (40 tests);
  the full Python suite rerun then passed.

Both rust units and the whole Python suite pass on the same tree when
rerun with nothing else from this card running. The rest of the scoped gate
(including the 7,958 s provider workspace test) was not rerun.

The only Rust change is the `src/lib.rs` `CONTRACTS` entry, so the card
needed no Windows-target Clippy. No test fixture changed, so no LLP64 scan
was needed. The fluent-bit-system route, opt-in current and the pinned
routes were not run (per the batch brief). No Lean change.
