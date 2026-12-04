# MISSING-CONTRACTS-31-OAUTH2-LIFECYCLE

USER DECISION 2026-12-04 (write the next prioritized missing contracts; five
cards #27-#31). Queue row **#31** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `53a2ad246`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code and no rule
change; no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-31-OAUTH2-LIFECYCLE** (USER DECISION 2026-12-04; queue row
#31; [report](README.md)). New provider module
`quirin-provider-fluent-bit:fluent_bit/oauth2_lifecycle.qv` declares all six
row-31 candidates in resource contract v1, each body read at `1a9b0d532`:
`flb_oauth2_create` returns an owned nullable context (fresh `flb_calloc`,
every failure path frees it, released by the already declared
`flb_oauth2_destroy`) and borrows `ins`, `auth_url` and `expire_sec`;
`flb_oauth2_token_get` returns `ctx->access_token` or `NULL`, a result
borrowed from `ctx` (ended by any later call naming `ctx`; in
`src/flb_oauth2.c` itself rule 13a withdraws it, since the body returns an
out-parameter local); `flb_oauth2_payload_clear`, `flb_oauth2_token_expired`,
`flb_oauth2_parse_json_response` and `flb_oauth2_jwt_destroy` borrow every
argument (`jwt_destroy` frees the members of a caller-held, usually stack,
`struct flb_oauth2_jwt` and never `jwt`). No candidate was omitted: none has
conditional custody. Call sites re-measured at `1a9b0d532` (8/1, 7/7, 6/6,
6/6, 6/6, 5/4; none a macro or static inline). Pinned with 0 flexible;
`contracts.py sync`/`check` exit 0. The fluent-bit-system comparison is
blocked by a route stall over the prepared `1a9b0d532` inputs, not by this
change (the base run made no progress for 2 h after the member-facts
pre-pass and was stopped; the tip run was withdrawn on the integrator's
instruction): no moved row and no Unknown -> Safe is claimed. The prediction
(no system row can move: no system unit calls any of the six) rests on the
probe; opt-in current is left to the integrator's batch measurement.

## Declarations

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_oauth2_create` | `src/flb_oauth2.c:1188-1206`, `:1208-1277` | `ins`, `auth_url`, `expire_sec` borrowed | `resource_return_owned(nullable)` |
| `flb_oauth2_payload_clear` | `src/flb_oauth2.c:1308-1318` | `ctx` borrowed | none |
| `flb_oauth2_token_get` | `src/flb_oauth2.c:1418-1429`, `:1374-1416` | `ctx` borrowed | `resource_return_borrowed_from(ctx, nullable)` |
| `flb_oauth2_token_expired` | `src/flb_oauth2.c:1463-1477` | `ctx` borrowed | none |
| `flb_oauth2_parse_json_response` | `src/flb_oauth2.c:459-587` | `json_data`, `json_size`, `ctx` borrowed | none |
| `flb_oauth2_jwt_destroy` | `src/flb_oauth2_jwt.c:247-270`, `:220-245` | `jwt` borrowed | none |

The module header cites each custody fact and lists what is NOT CLAIMED: the
token's lifetime beyond the borrow rule (a refresh by another thread after
`ctx->lock` is released is outside the vocabulary), that `ins` outlives the
context (`ctx->u` retains `ins->config`, as `flb_upstream_create` already
declares its `config` borrowed), that a second `flb_oauth2_jwt_destroy` of one
`jwt` is harmless (the members are not reset to NULL), and nullability beyond
the cited guards.

## Omissions

None. Each candidate's custody is unconditional: `flb_oauth2_create`'s context
is either returned or released on every path, and the other five never take,
release or retain their arguments.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses):
`flb_oauth2_jwt_destroy` 8/1 (9/1), `flb_oauth2_token_get` 7/7 (8/7),
`flb_oauth2_create` 6/6 (7/7), `flb_oauth2_payload_clear` 6/6 (7/7),
`flb_oauth2_token_expired` 6/6 (7/7), `flb_oauth2_parse_json_response` 5/4
(6/4). No candidate is a macro or a static inline.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed before the semantic commit.

**Blocked, not measured.** The fluent-bit-system route
([scripts/side.sh](scripts/side.sh), [scripts/system.sh](scripts/system.sh):
each side from its own `git archive` tree and release binary, over the
prepared `1a9b0d532` inputs, under a gate_slot audit slot) did not complete
at base `53a2ad246`: after the member-facts pre-pass (1,421 units, 977 read)
the single process ran at full CPU for 2 h with no output, its resident set
above the 7 GiB admission budget (peak 7,773,428 KiB), and gate_slot stopped
it as a stall (exit 124)
([run/system-route-stall.txt](run/system-route-stall.txt)). The base binary is
unchanged by this card, so the stall is the route's at these inputs (the
integrator reports the same for the other cards of the batch), not this
change's. The tip run (binary built from `47346f7c9`) was stopped while still
queued, on the integrator's instruction. No moved row and no Unknown -> Safe
move is claimed. Opt-in current is not run by this card; the integrator
measures it once for the batch. Pinned routes (`quirin-audit measure
--declared`) cannot run on this host.

Where a move could appear: only in units calling the six (`src/flb_oauth2.c`,
`src/flb_oauth2_jwt.c` and the six OAuth2 output plugins). A caller row
blocked only by one of these calls can move Unknown -> Safe on the
declaration it calls; `flb_oauth2_create`'s owned result can also expose a
real leak path of a caller that drops the context.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: 308 pinned, 0 flexible (302 before), the six
  new entries added, no existing entry changed.
- `python3 providers/contracts.py sync` then `check`: exit 0 (the first sync,
  before the pin, exits 1 asking for the pin, as designed). Every declaration
  loads into the `functions` table (`contract-inventory.lock`: module
  `fluent_bit/oauth2_lifecycle.qv`, 6 declarations, 22 clauses).
- No host path in `providers/`.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` (one
sorted insertion each, or generated: resolve by re-running pin and sync) and
the queue row #31 line of `missing-contracts-queue.md`. No hook point in any
analyser crate.

## Follow-ups

None registered: row #31 has no matrix follow-up, and no candidate was
omitted.

## Gate

Every command through `private/toolchain/env.sh`, heavy steps under
`scripts/gate_slot.py`; logs under the worktree's `private/mc31/`.

| Step | Exit | Counts |
|---|---|---|
| `cargo test -p qcore-compiler --test qcore_contract_corpus --test contract_view_census --test contract_loader` | 0 | 11 + 2 + 6 passed |
| `cargo test -p qcore-c-gateway --test neighbours --test prod_contracts` | 0 | 20 + 14 passed |
| `cargo test -p qcore-audit --test provider_selection --test source_contract_config` | 0 | 4 + 17 passed |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 12 passed |
| Windows-target Clippy (`--workspace --all-targets --target x86_64-pc-windows-msvc --keep-going -D warnings`, own target dir) | 0 | |
| `providers/contracts.py check` | 0 | |
| `scripts/check_report_hygiene.py` | 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |
| LLP64 fixture scan over changed tests | 2 | no test path changed; the scan refuses an empty path list |
| `scripts/gate_scope.py --base 53a2ad246` | not run | started, then stopped before any step completed, on the integrator's instruction (user decision: merge onto the batch tip; the batch's landing gate covers it) |

No expected value moved: the corpus and inventory tests read the regenerated
locks, and no literal list names this module. The Windows simulation applies
to touched gateway tests; this card touches none. No Lean change (no semantic
rule); `check_lean_audits.py` was not run separately and is covered by the
landing gate.
