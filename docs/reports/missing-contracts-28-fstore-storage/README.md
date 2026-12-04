# MISSING-CONTRACTS-28-FSTORE-STORAGE

Queue row **#28** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md)
(user decision 2026-12-04: write the next prioritized missing contracts).
Base `53a2ad246`. Contracts read and pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No gateway rule, schema, route or
Lean change. Prediction: [PREDICTION.md](PREDICTION.md) (committed before the
semantic commit).

## Re-measured candidates at 1a9b0d532

Static call sites under `src/` and `plugins/` (declarators excluded;
`private/mc28/count.py` over the prepared checkout). None is a macro or
static inline; every one is an external function of `src/flb_fstore.c` or
`src/flb_storage.c`.

| Function | Calls / files | Outcome |
|---|---:|---|
| `flb_fstore_stream_create` | 9 / 7 | declared |
| `flb_fstore_file_content_copy` | 8 / 6 | declared (C04.13 out slot) |
| `flb_fstore_file_meta_set` | 7 / 5 | declared |
| `flb_fstore_file_create` | 7 / 5 | declared |
| `flb_fstore_file_append` | 7 / 5 | declared |
| `flb_storage_input_create` | 5 / 5 | omitted, fail-closed |

43 call sites in 13 files (the queue's 49 / 7 were measured at `046accf6`).

## Declarations (`fluent_bit/fstore_storage.qv`)

The module header cites every body line; summary:

- `flb_fstore_stream_create(fs, stream_name)`: `fs`, `stream_name` borrowed;
  result `resource_return_borrowed_from(fs, nullable)`. Both non-NULL returns
  are streams linked in `fs->streams` (an existing one, or a new `flb_calloc`
  one added by `mk_list_add`), freed only through `flb_fstore_destroy(fs)`.
  `stream_name` is copied by `cio_stream_create` (`strdup`).
- `flb_fstore_file_create(fs, fs_stream, name, size)`: all borrowed; result
  `resource_return_borrowed_from(fs_stream, nullable)`: the new file is linked
  into `fs_stream->files` before it is returned and every failure path frees
  its partial allocations and returns `NULL`. Under C04.3.4 a borrowed result
  passed to `flb_fstore_file_delete`'s `resource_released` position is refused
  (`Unknown`), never accused.
- `flb_fstore_file_meta_set(fs, fsf, meta, size)`, `flb_fstore_file_append(fsf,
  data, size)`: all borrowed, `resource_return_none()`; ChunkIO copies `meta`
  and `data` (`memcpy` in `cio_meta_write`, `cio_file_write_metadata`,
  `cio_memfs_write`, `cio_file_write`).
- `flb_fstore_file_content_copy(fs, fsf, out_buf, out_size)`: the audited
  out-parameter. It returns `0` exactly when `cio_chunk_get_content_copy`
  returns `CIO_OK` (`0`); both backends (`cio_memfs_content_copy`,
  `cio_file_content_copy`) write `*out_buf` only after a successful
  `malloc(size + 1)`, immediately before returning `0`, and every failure arm
  returns `-1` with the slot unwritten. Declared as
  `resource_on_return(eq, 0, resource_out(out_buf, nonnull))` and
  `resource_on_return(ne, 0, resource_borrowed(out_buf))`, the same shape as
  librdkafka's `compress_out.qv`; other formals borrowed.

## Fail-closed omission

`flb_storage_input_create` (`src/flb_storage.c:527-623`) stays uncontracted.
On its success path only it stores a fresh `struct flb_storage_input` in
`in->storage` that retains `cio` (`si->cio = cio`, line 618). That retention
depends on the return code, which `resource_retained_by` cannot guard
(C04.14.1 admits only integer-parameter guards), and the holder is a
caller-supplied formal, which rule 12t refuses anyway. A plain borrowed
declaration would forget the retention (C04.14 forbids reducing a retention to
a borrow). The body also overwrites `in->storage` unconditionally and, on a
stream type mismatch, destroys a `cio`-owned stream (line 600).

## Not claimed, and an open tension

The five declarations state custody only. Their failure arms reach
`flb_error` (and through it `flb_log_print`'s `cmt_counter_inc`) and
ChunkIO's `cio_log_*` callback (the fstore context's static `log_cb`,
`src/flb_fstore.c:27-44`). W46-FLUENT-ACCOUNTING-LOG-CALLBACK-EFFECT and
W46-FLUENT-METADATA-CALLBACK-EFFECT record that a borrowed-only declaration is
applied as counted-user neutral outside its defining unit, and an earlier card
held back `flb_input_chunk.c` helpers for that reason. The queue's landed
modules (#13 `flb_fstore_file_delete`, #20 `flb_fstore_destroy` and others)
declare such functions borrowed-only, and this card follows that pattern as
its brief directs; the tension is recorded as an amendment to
W46-FLUENT-METADATA-CALLBACK-EFFECT so a card that discharges it revisits these
declarations too. Also not claimed: `flb_fstore_stream_create`'s
`flb_sds_printf` result being non-NULL, the allocation-failure arm's
`cio_stream_destroy` of a pre-existing ChunkIO stream (`fs`'s interior), the
bytes copied, `*out_size`, and metadata or content sizes.

## Pins

`quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
quirin-provider-fluent-bit` (this tree's release binary): `quirin-provider-fluent-bit: 307 pinned, 0 flexible`, the five new functions added, recorded at git `1a9b0d532ff37`.
`providers/contracts.py sync` then `check`: both exit 0. The lock diffs
(`contracts.lock` +5 entries, `contract-inventory.lock`,
`contract-load-path.json`) are additions only and contain no host path.

## Measurement

**Probe (static, recorded in [PREDICTION.md](PREDICTION.md)).** No unit of
the fluent-bit-system selection calls any of the five declared functions; its
only candidate site is `src/flb_storage.c:651` (`flb_storage_input_create`,
left uncontracted). Prediction: no status or leaf move on the system route.

**System route: not measured to completion.** Base `53a2ad246` was run from
its own `git archive` tree and release binary with
`docs/reports/fb-retry-or6-element-identity/scripts/system.sh` re-pointed at
the prepared `1a9b0d532` inputs (`--jobs 3` for a 7 GiB audit slot), through
`gate_slot.py audit`. It finished the member-facts pre-pass (1,421 units,
469 s) and then wrote nothing for two hours while holding about 7.5 GiB
(peak 7,836,932 KiB, above the 7,168 MiB admission budget in 386 samples);
`gate_slot` stopped it under its 2 h stall timeout (exit 124, the command's
own 143). The tip run (`1b789b3a6`, its own archive and binary, built) was
queued behind it and stopped by this card before it started, since no base
report existed to compare against. So there is no measured moved-row list:
the prediction (`route system` / `none`) stands unverified, and no Unknown ->
Safe move is claimed. Raw logs: `private/mc28/sys-base{,.log}` and
`private/gate-slot/20261203T174224Z-687698-audit.json` in this worktree.
The opt-in `current` route was not run (the integrator measures it once for
the batch). Pinned routes (`quirin-audit measure --declared`) cannot run on
this host; not attempted.

## Gate

All through `private/toolchain/env.sh` and `gate_slot.py`; logs under this
worktree's `private/` (`gate/`, `mc28/`).

- Scoped gate `python3 scripts/gate_scope.py --base 53a2ad246 --out
  private/gate`: submodules, fmt, Clippy (workspace and the four per-crate
  runs), both reevaluation probes, provider package build/verify (5
  packages): exit 0. Rust suite: 278 units, 3,527 passed, 0 failed,
  10 ignored. Python: 861 tests, 1 failure, this card's own stale
  `docs/reports/INDEX.md`; regenerated with `scripts/build_docs_index.py`,
  then the whole suite reran: 861 tests OK. **Incomplete:** the gate's
  provider workspace `cargo test` waited over an hour for the `rust-suite`
  slot, blocked by other cards' system-route audits that had stopped making
  progress (the same stall as this card's base run, one under an 8 h stall
  timeout), so this card stopped its gate there. Run instead: provider fmt and
  Clippy (`--workspace --all-targets --locked --offline -D warnings`) exit 0,
  and the provider crate's own tests below.
- Expected-value tests (`private/mc28/evtests.sh`, `rust-suite` slot):
  `qcore-compiler` `qcore_contract_corpus` 6, `contract_view_census` 2,
  `contract_loader` 11; `qcore-c-gateway` `neighbours` 20, `prod_contracts`
  14; `qcore-audit` `provider_selection` 17, `source_contract_config` 12;
  `quirin-provider-fluent-bit` 4: all passed, every exit 0. No pinned
  expectation moved (the counts come from the regenerated locks; no literal
  list names the queue modules).
- Windows-target Clippy (`--workspace --all-targets --target
  x86_64-pc-windows-msvc --keep-going -D warnings`, `private/win-target`):
  exit 0.
- No test or C fixture changed: the LLP64 scan over the changed tests has no
  path to scan (it refuses an empty list, exit 2); `--all tests crates`
  exits 0. The Windows simulation applies to touched gateway tests, of which
  there are none.
- `scripts/check_report_hygiene.py` 0; `apply_amendments.py --check
  --profiles-base 53a2ad246` 0; `gen_rule_docs.py` and `gen_lean_roots.py`
  wrote nothing.

## Files likely to conflict

All mechanical, resolved by re-running pin and sync (one sorted insertion
each): `providers/quirin-provider-fluent-bit/src/lib.rs` (before
`hash_table_publication.qv`), `cycle19-resource-contracts.json` (same
position), `providers/contract-load-path.json`,
`providers/quirin-provider-fluent-bit/contracts.lock`,
`providers/quirin-provider-fluent-bit/contract-inventory.lock`, and row #28
of `missing-contracts-queue.md`. No code hook point.
