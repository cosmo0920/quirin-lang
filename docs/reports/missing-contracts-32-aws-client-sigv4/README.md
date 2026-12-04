# MISSING-CONTRACTS-32-AWS-CLIENT-SIGV4

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r127, rows #32-#36). Queue row **#32** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `27f1d9c55`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code and no rule
change; no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-32-AWS-CLIENT-SIGV4** (USER DECISION 2026-12-04; queue row #32; [report](README.md)). New provider module `quirin-provider-fluent-bit:fluent_bit/aws/aws_client_sigv4.qv` (under `aws/` by the module-placement decision of 2026-12-04: every declared function is defined in `src/aws/`) declares seven of the nine row-32 candidates in resource contract v1, each body read at `1a9b0d532`: `flb_aws_client_destroy` releases `aws_client` (nullable: the `if (aws_client)` guard decides only which members are freed, `flb_free(aws_client)` is unconditional inside it); `flb_aws_imds_destroy` releases `ctx` (nonnull: no guard); `flb_aws_endpoint` returns an owned nullable `flb_calloc` buffer released by `flb_free`; `flb_aws_error` returns an owned nullable `flb_sds_t` released by `flb_sds_destroy`; `flb_aws_aggregation_reset`, `flb_aws_print_xml_error` and `flb_aws_print_error` borrow every argument. Omitted fail-closed: `flb_sts_provider_create` (indirect call `generator->create()` with unproven effects; the result retains `base_provider`, `region`, `proxy`, `tls` and an interior pointer of `sts_endpoint`) and `flb_signv4_do` (indirect call `provider->provider_vtable->get_credentials`, nine implementations, effects unproven). Call sites re-measured at `1a9b0d532` (9/7, 9/8, 7/7, 7/6, 7/5, 6/2, 6/2, 6/3, 5/3; none a macro or static inline). Pinned with 0 flexible (329 -> 336, no existing entry changed); `contracts.py sync`/`check` exit 0. Not measured by the card (batch brief: the fluent-bit-system route stalls on this host at these inputs; the integrator measures the batch once): no moved row and no Unknown -> Safe is claimed. The prediction (no system row can move: no system unit calls any of the nine) rests on the probe.

## Declarations

Module `quirin-provider-fluent-bit:fluent_bit/aws/aws_client_sigv4.qv`. It sits
under `aws/` by the user decision of 2026-12-04 on module placement (a module
mirrors the Fluent Bit source directory of what it declares): every declared
function is defined in `src/aws/`. The row's one `src/`-level candidate,
`flb_signv4_do` (`src/flb_signv4.c`), is omitted, so no flat
`fluent_bit/aws_client_sigv4.qv` module exists.

| Function | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|
| `flb_aws_client_destroy` | `src/aws/flb_aws_util.c:323-339` | `aws_client` released, nullable | none |
| `flb_aws_endpoint` | `src/aws/flb_aws_util.c:105-147` | `service`, `region` borrowed | `resource_return_owned(nullable)`, released by `flb_free` |
| `flb_aws_error` | `src/aws/flb_aws_util.c:736-739`, `:742-810` | `response`, `response_len` borrowed | `resource_return_owned(nullable)`, released by `flb_sds_destroy` |
| `flb_aws_aggregation_reset` | `src/aws/flb_aws_aggregation.c:102-107` | `buf` borrowed | none |
| `flb_aws_print_xml_error` | `src/aws/flb_aws_util.c:602-626`, `:639-671` | all borrowed | none |
| `flb_aws_print_error` | `src/aws/flb_aws_util.c:677-702`, `:742-810` | all borrowed | none |
| `flb_aws_imds_destroy` | `src/aws/flb_aws_imds.c:101-108` | `ctx` released, nonnull | none |

Points the brief asked to audit:

- `flb_aws_client_destroy`: the member frees are conditional on the member
  being set (`upstream`, `extra_user_agent`, and `http_cb_ctx` under
  `FLB_HAVE_HTTP_CLIENT_DEBUG`, whose `flb_callback_destroy`,
  `src/flb_callback.c:118-134`, invokes no callback), but `flb_free(aws_client)`
  runs on every path inside the `if (aws_client)` guard: the client itself is
  released unconditionally when non-NULL, the same shape as the declared
  `flb_aws_provider_destroy`.
- `flb_aws_endpoint`: the owned result is a `flb_calloc` buffer; its release is
  `flb_free` (declared in `resource_memory.qv`), not `flb_sds_destroy`.
- `flb_aws_error`: the owned result is an `flb_sds_create_len` copy; its
  release is `flb_sds_destroy` (declared in `resource_memory.qv`).
- `flb_aws_imds_destroy`: no null guard (`ctx->imds_v2_token` is read first),
  so `ctx` is released nonnull; the stored `ec2_imds_client` is not destroyed.

The module header cites each custody fact and lists what is NOT CLAIMED: the
client's members beyond the cited frees, that a second destroy is harmless,
that `flb_aws_imds_destroy` accepts `NULL`, and nullability beyond the cited
guards.

## Omissions

- `flb_sts_provider_create` (`src/aws/flb_aws_credentials_sts.c:287-372`):
  calls the caller-supplied `generator->create()` (`:341`), an indirect call
  whose effects are unproven (the default generator returns
  `flb_aws_client_create`, tests and plugins pass their own). The result also
  retains `base_provider` (`:340`, `:347`), `region` (`:348`), `proxy`
  (`:352`), `tls` (through `flb_upstream_create`, `:354`) and, for a custom
  endpoint, an interior pointer of `sts_endpoint` (`removeProtocol`, `:328`;
  `destroy_fn_sts` does not free it when `custom_endpoint`). Its release,
  `flb_aws_provider_destroy`, is declared, but the creation is not provable
  under fail-closed.
- `flb_signv4_do` (`src/flb_signv4.c:1149-1252`): its first statement is the
  indirect call `provider->provider_vtable->get_credentials(provider)`
  (`:1167`), with nine implementations at the pin (`src/aws/*` seven,
  `plugins/out_s3/s3.c:248`, `tests/runtime/out_s3.c:2530`), effects
  unproven. The rest of the body is unconditional (every failure path destroys
  what it created and returns `NULL`; the result is an owned `flb_sds_t` from
  `flb_signv4_add_authorization` released by `flb_sds_destroy`), so a
  declaration becomes possible once the vtable's effects are.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses):
`flb_sts_provider_create` 9/7 (10/8), `flb_aws_client_destroy` 9/8 (10/9),
`flb_signv4_do` 7/7 (8/8), `flb_aws_endpoint` 7/6 (8/7), `flb_aws_error` 7/5
(8/5), `flb_aws_aggregation_reset` 6/2 (7/3), `flb_aws_print_xml_error` 6/2
(7/3), `flb_aws_print_error` 6/3 (7/4), `flb_aws_imds_destroy` 5/3 (6/3).
Every candidate is an `extern` function with a prototype in
`include/fluent-bit/`; none is a macro or a static inline, and none was
declared under `providers/*/contracts` at the base.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`b88209b08`) before the semantic commit.

**Not measured by this card**, per the batch brief: the fluent-bit-system
route stalls on this host over the prepared `1a9b0d532` inputs (r126), and
the integrator measures the batch once. Opt-in current and every full-route
audit were not run. Pinned routes (`quirin-audit measure --declared`) cannot
run on this host. No moved row and no Unknown -> Safe move is claimed. The
probe ([scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt)) finds no call to any
of the nine in the eight fluent-bit-system units (the only textual match,
`flb_aws_error_reporter_clean` in `src/flb_engine.c`, is another function).

Where a move could appear: only in units calling the seven (`src/aws/*.c`,
`out_kinesis_firehose`, `out_kinesis_streams`, `out_cloudwatch_logs`,
`out_s3`, `out_bigquery`, `filter_aws`). A caller row blocked only by one of
these calls can move Unknown -> Safe; the owned `flb_aws_endpoint` /
`flb_aws_error` results can also expose a real leak path of a caller that
drops them.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: 336 pinned, 0 flexible (329 before), the
  seven new entries added, no existing entry changed (the lock diff has no
  removed line). The first attempt, before the module was listed in
  `src/lib.rs`, was refused with `QI014: ... owned modules differ from the
  contract directory: unlisted ["fluent_bit/aws/aws_client_sigv4.qv"]`; the
  module list is hand-maintained and sorted, and the nested path sorts first.
- `python3 providers/contracts.py sync` then `check`: exit 0 (the first sync,
  before the pin, exits 1 asking for the pin, as designed). Every declaration
  loads into the `functions` table (`contract-inventory.lock`: module
  `fluent_bit/aws/aws_client_sigv4.qv`, 7 declarations, 29 clauses); the
  nested module is accepted by the loader, sync and the load path (`modules`
  and `resource_view`).
- No host path in `providers/`.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` (one
sorted insertion each; the locks and load path are generated, resolve them by
re-running pin and sync; the cycle19 manifest is hand-edited, keep every
card's line), `docs/reports/INDEX.md` (regenerate) and the queue row #32 line
of `missing-contracts-queue.md`. No hook point in any analyser crate.

## Follow-ups

None registered in the acceptance matrix. The two omissions are recorded in
the queue row: `flb_signv4_do` becomes declarable once the
`flb_aws_provider_vtable.get_credentials` implementations' effects are
proven; `flb_sts_provider_create` additionally needs the generator callback
and its multiple retentions stated.

## Gate

Every command through `private/toolchain/env.sh`, builds and tests under
`scripts/gate_slot.py`; logs under the worktree's `private/mc32/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `cargo build --release -p qcore-audit --bin quirin-audit` (build slot) | 0 | |
| `quirin-audit pin --source-root <prepared checkout> --crate quirin-provider-fluent-bit` | 2, then 0 | first refused (QI014, module not yet listed in `src/lib.rs`); then 336 pinned, 0 flexible |
| `providers/contracts.py sync` | 1, then 0 | before the pin it asks for the pin, as designed |
| `providers/contracts.py check` | 0 | |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` (rust-suite slot) | 0 | 4 passed, 0 doc-tests |
| `scripts/apply_amendments.py <file> --check` | 0 | |
| `scripts/check_report_hygiene.py` | 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |
| `scripts/gate_scope.py --base 27f1d9c55 --out private/gate` (at `769625ca2`) | 1 | every step 0 except `rust-suite` (exit 101: 279 units, 3,529 passed, 7 failed, 10 ignored): fmt, Clippy (scoped, 5 runs), both probes, Python 861 tests, provider package build/verify, provider workspace tests 190 passed / 1 ignored, provider fmt and Clippy |
| the four failing targets after `d15fe4391` (`contract_loader`, `neighbours`, `prod_contracts`, `provider_selection`; rust-suite slot) | 0 | 11 + 20 + 14 + 17 passed |
| the scoped gate's `rust-suite` step re-run unchanged (same 7 packages, 43 targets) and the Python suite, after `d15fe4391` (rust-suite slot) | 0, 0 | 279 units, 3,536 passed, 0 failed, 10 ignored; 861 tests |

The seven failures were one cause: `cycle19-resource-contracts.json` (the
hand-maintained manifest the production-contract tests load) did not list the
new module, so it named 117 modules against the 118 the inventory locks hold
(and 980 against 987 v1 declarations). `d15fe4391` adds the line; the
`gate_scope.py --plan` scope after it is the same 7 packages and 43 targets,
so the re-run covers it. The rest of the scoped gate (provider package build,
provider workspace tests, Clippy) was not re-run: the fix touches only that
root manifest, which no provider crate reads.

Not run, per the batch brief: the full gate, the fluent-bit-system route,
opt-in current and every full-route audit; Windows-target Clippy (no Rust
code changed beyond the `src/lib.rs` module list); the LLP64 fixture scan
(no test fixture added or changed). No Lean change (no semantic rule).
