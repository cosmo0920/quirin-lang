# MISSING-CONTRACTS-56-CFL-VARIANT-KVLIST-SDS

USER DECISION 2026-12-04: work the remaining queue rows five at a time (this
is batch r132). This card is queue row **#56** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
The base is `36efb14d0` and the contracts are pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. The card adds one provider
contract module only: no analyser code, no rule and no Lean.

## Increment

**MISSING-CONTRACTS-56-CFL-VARIANT-KVLIST-SDS** (USER DECISION 2026-12-04; batch r132, card R132-56; queue row #56; [report](../../reports/missing-contracts-56-cfl-variant-kvlist-sds/README.md)). The new provider module `quirin-provider-cfl:cfl/variant_kvlist_sds.qv` is flat, because every candidate is defined directly in `lib/cfl/src/`. It declares seven of the ten row-56 candidates in resource contract v1, each against the bundled CFL body at `1a9b0d532`. `cfl_variant_create_from_bytes` states its copying arm under `resource_literal_argument(referenced, 0)` and returns an owned nullable heap variant released by the declared `cfl_variant_destroy`; all nine calls pass `CFL_FALSE`. `cfl_kvlist_insert_kvlist_s` takes the return-code disposition of the landed `cfl_kvlist_insert_kvlist`: `value` is consumed on 0 and the caller's otherwise. `cfl_sds_increase` is `resource_return_reallocated(s, nullable)` over `resource_owned(s, nullable)`, the `cfl_sds_cat` reading for the same heap and arena growth. `cfl_kvlist_fetch_s` returns a child borrowed from `list`, as `cfl_kvlist_fetch`. `cfl_arena_options_init`, `cfl_kvlist_contains` and `cfl_sds_avail` only borrow. Three are omitted fail-closed: `cfl_variant_create_from_kvlist` and `cfl_variant_create_from_array` hand `value` to the result exactly when it is non-NULL, which no v1 disposition states (CFL-RESULT-NULLNESS-HANDOFF), and `cfl_kvlist_create_like` selects its heap or arena arm by `parent->arena`, a member that `resource_return_owned_unless` cannot key on (new vocabulary follow-up CFL-OWNED-UNLESS-MEMBER). Call sites re-measured at `1a9b0d532` equal the queue's; none is a macro or static inline. The crate was pinned with 0 flexible (77 pinned, 7 added, insertions only), and the seven declarations are in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity. `contracts.py sync`/`check` exit 0. The prediction rests on the probe: no fluent-bit-system row moves, because no system unit calls a candidate. The card ran the scoped gate only; the integrator runs the full gate on `integrate/r132`.

## Declarations

Module `quirin-provider-cfl:cfl/variant_kvlist_sds.qv`. It is flat under
`cfl/` because every function is defined directly in `lib/cfl/src/`
(`cfl_variant.c`, `cfl_kvlist.c`, `cfl_sds.c`, `cfl_arena.c`). The module
header cites each fact by file and line and carries the NOT CLAIMED list.

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `cfl_variant_create_from_bytes` | `cfl_variant.c:255-288` | `requires resource_literal_argument(referenced, 0)`; `value`, `length`, `referenced` borrowed | `resource_return_owned(nullable)`, released by `cfl_variant_destroy` (`cfl/sds_lifetime.qv`) |
| `cfl_kvlist_insert_kvlist_s` | `cfl_kvlist.c:407-437` | `list`, `key`, `key_size` borrowed; `value`: `eq 0` `resource_consumed(value, nullable)`, `ne 0` `resource_owned(value, nullable)` | none (`i32`) |
| `cfl_arena_options_init` | `cfl_arena.c:226-234` | `options` borrowed | none (`void`) |
| `cfl_sds_increase` | `cfl_sds.c:142-192` | `s` `resource_owned(s, nullable)`, `len` borrowed | `resource_return_reallocated(s, nullable)` |
| `cfl_kvlist_contains` | `cfl_kvlist.c:762-791` | `kvlist`, `name` borrowed | none (`i32`) |
| `cfl_kvlist_fetch_s` | `cfl_kvlist.c:525-552` | `list`, `key`, `key_size` borrowed | `resource_return_borrowed_from(list, nullable)` |
| `cfl_sds_avail` | `cfl_sds.c:51-61` | `s` borrowed | none (`usize`) |

The readings that decide custody:

- **`cfl_variant_create_from_bytes`.** With `referenced` non-zero the variant
  stores the caller's `value` (`:269-270`) and `cfl_variant_destroy` never
  frees it (`:624-626`): a retention v1 cannot guard by a non-zero test. The
  declaration therefore states the copying arm only, under
  `resource_literal_argument(referenced, 0)` (C04.5), as the landed
  `cfl_kvlist_insert_bytes` and `cfl_variant_create_from_bytes_in` do. On
  that arm the bytes are copied by the heap `cfl_sds_create_len` (`:278`),
  every failure frees the `calloc`ed variant and returns NULL, and the
  result is a heap variant (`arena = NULL`, `:415`) that `cfl_variant_destroy`
  frees with its sds. All nine calls in `src/` and `plugins/` pass
  `CFL_FALSE` (`cfl.h:23`, `0`), so the premise holds at every call site.
- **`cfl_kvlist_insert_kvlist_s`.** It is the `_s` body behind the landed
  `cfl_kvlist_insert_kvlist` (`cfl/sds_lifetime.qv`, card
  CALLEE-RETENTION-CLASS1), and takes the same return-code disposition
  (C04.13). Every -1 return precedes any change to `value` or undoes it (a
  refused claim releases the fresh variant, `cfl_variant.c:605-608`). The -2
  return, after `cfl_kvlist_insert_s` refuses, clears the claim
  (`cfl_container_release_variant`, `cfl_container.c:577-601`), detaches
  `value` from the variant and destroys only the variant
  (`cfl_kvlist.c:428-434`). Only the 0 return leaves `value` owned by the
  list, through its variant.
- **`cfl_sds_increase`.** A NULL result leaves `s` live: a NULL `s`, a size
  overflow, a failed arena `sds_alloc` or a failed `realloc`. A non-NULL
  result replaces `s`: `s` itself for `len == 0`, a new arena string after
  `cfl_sds_destroy(s)` (`:178`), or the `realloc`ed block. This is the
  reading the landed `cfl_sds_cat` carries for the same growth, including
  its arena arm.
- **`cfl_kvlist_fetch_s`.** It returns `pair->val`, a child the list keeps,
  or NULL, as the landed `cfl_kvlist_fetch` (C04.3.4). The C04.3.4
  body validation applies only in the defining unit, `cfl_kvlist.c`, which is
  not a Fluent Bit `src/` or `plugins/` unit.
- **The borrowers.** `cfl_arena_options_init` zeroes the caller's struct and
  sets `struct_size`; the function-pointer members are zeroed, never set.
  `cfl_kvlist_contains` and `cfl_sds_avail` read only.

## Omissions

| Function | Body | Reason |
|---|---|---|
| `cfl_variant_create_from_kvlist` | `cfl_variant.c:373-390` | Hands the caller's `value` to the result exactly when the result is non-NULL (`cfl_container_claim_kvlist`, `:379-384`); a NULL result (allocation or claim failure) leaves it the caller's. C04.13 dispositions need a signed integer status; v1 has no disposition keyed on a pointer result's nullness (open follow-up CFL-RESULT-NULLNESS-HANDOFF). |
| `cfl_variant_create_from_array` | `cfl_variant.c:354-371` | The same, with `cfl_container_claim_array` (`:360-365`). |
| `cfl_kvlist_create_like` | `cfl_kvlist.c:118-125` | Returns `cfl_kvlist_create_in(parent->arena)`: a caller-owned heap list when `parent->arena` is NULL, a block the arena keeps otherwise. The arm is selected by a member of `parent`, not by a parameter's nullness, so `resource_return_owned_unless(p, n)` (C04.3.7) cannot state it. |

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt) (calls/files in
Fluent Bit `src/` and `plugins/`); the figures equal the queue's.

| Function | Calls/files | Declared |
|---|---|---|
| `cfl_variant_create_from_kvlist` | 12/9 | omitted |
| `cfl_variant_create_from_array` | 10/8 | omitted |
| `cfl_variant_create_from_bytes` | 9/6 | yes (9 of 9 pass `CFL_FALSE`) |
| `cfl_kvlist_create_like` | 5/2 | omitted |
| `cfl_kvlist_insert_kvlist_s` | 5/2 | yes |
| `cfl_arena_options_init` | 4/4 | yes |
| `cfl_sds_increase` | 4/4 | yes |
| `cfl_kvlist_contains` | 3/3 | yes |
| `cfl_kvlist_fetch_s` | 3/3 | yes |
| `cfl_sds_avail` | 3/3 | yes |

Each candidate has one definition in `lib/cfl/src/` and a plain prototype in
`lib/cfl/include/cfl/`: none is a macro or static inline. None was declared
under `providers/*/contracts` on the base.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`ab5ea1d39`) after the probe (`27a7db501`) and before the module
commit (`2f641d69f`). [scripts/system_refs.sh](scripts/system_refs.sh) writes
[run/probe-system-refs.txt](run/probe-system-refs.txt): none of the eight
fluent-bit-system units calls a candidate. Per the batch brief this card
does not run the system route, opt-in current or the full gate; the
integrator measures the batch on `integrate/r132`. No moved row is claimed.

## Pin and provider checks

- `python3 providers/contracts.py sync` before the pin: exit 1, asking for
  the pin (as designed).
- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-cfl`: exit 0, 77 pinned, 0 flexible (70 before); the seven
  entries were added and the `contracts.lock` diff is insertions only (203
  lines). No existing entry changed.
- `contracts.py sync` after the pin: exit 0. `contract-inventory.lock`
  records `cfl/variant_kvlist_sds.qv` with 7 declarations and 32 clauses.
  `contracts.py check`: exit 0.
- Live routes' revisions (USER DECISION 2026-12-05), `quirin-audit pin
  --source-root <tree> --check --crate quirin-provider-cfl` (read only):

  | Revision | This card's 7 | Crate-wide line | Exit |
  |---|---|---|---|
  | `66910c10` | 7 in force through the `1a9b0d532` identity | 44 recorded, 33 in force via another revision, 0 not in force, 0 stale | 1 |
  | `046accf6` | 7 in force through the `1a9b0d532` identity | 46 recorded, 31 via another, 0 not in force, 0 stale | 1 |
  | `6d12f29c` | 7 in force through the `1a9b0d532` identity | 2 recorded, 75 via another, 0 not in force, 0 stale | 1 |

  Only "not recorded" lines are reported, the expected result; no
  `--function` pin and no revision-specific omission was needed.
- Registered by hand in `providers/quirin-provider-cfl/src/lib.rs`
  (`CONTRACTS`, sorted, last) and `cycle19-resource-contracts.json` (end of
  the cfl group). No host path under `providers/`.

Logs: worktree `private/mc56/` (`build.log`, `sync1.log`, `pin.log`,
`sync2.log`, `check.log`, `check-{66910c10,046accf6,6d12f29c}.log`) and
`private/gate/`.

## Files likely to conflict

No other r132 card is in `quirin-provider-cfl`. Shared files:

- `providers/contract-load-path.json`: rerun `contracts.py sync`.
- `cycle19-resource-contracts.json`: keep every card's line.
- `docs/reports/INDEX.md`: regenerate.
- `missing-contracts-queue.md`: only the row #56 line.

## Follow-ups

- **CFL-RESULT-NULLNESS-HANDOFF** (open, extended): add
  `cfl_variant_create_from_kvlist` (12/9) and `cfl_variant_create_from_array`
  (10/8) to its scope, beside the `_in` pair.
- **CFL-OWNED-UNLESS-MEMBER** (new vocabulary follow-up): an owned-unless
  result whose arm is selected by a member of a parameter
  (`parent->arena`), not the parameter's own nullness. It would cover
  `cfl_kvlist_create_like` (5/2: `plugins/processor_content_modifier/cm_opentelemetry.c` and
  `cm_logs.c`).
- `providers/quirin-provider-cfl/README.md` still says "6 modules"; stale
  before this card, left unchanged.
- **Base rust-suite failure** (for the integrator): `contract_loader`'s
  `production_contracts_preserve_the_previous_resource_modes` fails at base
  `36efb14d0` on `flb_output_task_singleplex_enqueue`'s new guarded exit
  clauses (`83e0c6719`); its pinned previous modes need the reviewed update
  on `integrate/r132` before the full gate.

## Gate

Every command ran through `private/toolchain/env.sh`; builds and the gate
ran under `scripts/gate_slot.py`. Logs are under the worktree's
`private/mc56/` and `private/gate/` (`gate.json`).

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 36efb14d0` (scoped; tree `2f641d69f` plus the then-uncommitted records of `09877d942`) | 1 | 17 steps. **Passed:** submodules, fmt and the five Clippy steps 0; both probes 0; Python 861 tests OK; provider packages built and verified; provider workspace tests 190 passed, 0 failed, 1 ignored (14,882 s); provider fmt and Clippy 0. **Failed:** rust-suite (279 units, 3,547 passed, **1 failed**, 10 ignored, 1,643 s) |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-cfl --locked --offline` | 0 | 2 passed (doc-tests 0) |
| `providers/contracts.py sync` (before pin / after pin) / `check` | 1 / 0 / 0 | before-pin exit asks for the pin, as designed |
| `quirin-audit pin --crate quirin-provider-cfl` at `1a9b0d532` | 0 | 77 pinned, 0 flexible, +7, insertions only |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | the 7 in force at each; 0 not in force, 0 stale crate-wide |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | 10 index files written |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | no file changed |

**The rust-suite failure is not this card's.** The one failed unit is
`qcore-compiler::test::contract_loader`,
`production_contracts_preserve_the_previous_resource_modes`
(`compiler/tests/contract_loader.rs:1465`): the loaded contract of
`flb_output_task_singleplex_enqueue` now carries `dispatch_state` exit
guards that the test's pinned previous modes (`:814`) lack. Base commit
`83e0c6719` ("counted-users: add state-conditioned exit clauses ... update
output_singleplex.qv") changed that fluent-bit contract; this card touches
only the cfl crate. It is a base failure at `36efb14d0`, left to the
integrator (follow-up below), not fixed here.

The only Rust change is the `src/lib.rs` `CONTRACTS` entry, so no
Windows-target Clippy is needed; no test fixture changed, so no LLP64 scan.
No Lean change. The system route, opt-in current and the full gate were not
run (batch brief).
