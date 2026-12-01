# W44-CALLEE-NO-CORPUS-BODY: prediction

Frozen before any tip measurement. Base `0da0e95c9`.

**Disclosure.** The declarations (sections appended to
`quirin-provider-libc`'s `libc/{stdlib,threads,unistd,time,stdio}.qv`, the
new `quirin-provider-fluent-bit` module `fluent_bit/scalar_helpers.qv` and a
section of `fluent_bit/time.qv`) and their fixtures
(`crates/qcore-c-gateway/tests/cfl_mpack_external_declarations/w44_callee_no_corpus_body.rs`)
were drafted in the worktree before this file was committed. They were run
only through `providers/contracts.py sync`, `quirin-audit pin` and the
fixtures. The base runs below are the only native measurements taken.

## Probe at base (committed: `scripts/recount.py`, `artifacts/recount-base.json`)

* Opt-in `current --monkey-linked`: 1,223 Safe / 2 Pending / 3,572 Unknown
  / 7 Unsafe. 150 callees with no body in any analysed unit (header and
  `#include`d bodies set apart: 81 callees, 352 leaves), 395 leaves, 206
  Unknown rows naming one, 15 rows blocked by one alone.
* fluent-bit-system: 126 Safe / 318 Unknown / 4 Unsafe. 119 callees, 473
  leaves, 50 rows naming one, 18 rows blocked by one alone (9 functions,
  each in the static and the shared unit).
* Declared by the card: libc `strncasecmp`, `strspn`, `atof`, `rand`,
  `cnd_signal`, `cnd_broadcast`, `pread`, `isatty`, `chdir`, `setegid`,
  `seteuid`, `strptime`, `fgets`, `feof`; Fluent Bit `flb_kv_init`,
  `flb_utils_bool`, `flb_utils_size_to_bytes`, `flb_utils_time_to_seconds`,
  `flb_utils_bytes_to_human_readable_size`, `flb_log_get_level_str`,
  `flb_mp_count`, `flb_random_bytes`, `flb_time_get`.
* `scripts/upper_bound.py` over those names: the rows whose every leaf is
  an uncontracted call to one of them. Opt-in: `rd_kafka_timers_interrupt`,
  `mk_user_undo_uidgid`, `mk_utils_gmt2utime`, `tls_pread`. System:
  `prop_key_check` and `random_uniform` (each twice). The other touched rows
  keep at least one other leaf.

## Predicted moves

* Opt-in current: the four rows above move Unknown -> Safe (Safe +4,
  Unknown -4); no other status move; the card's 20 leaves (15 callees) leave every
  row that named them, unless a declaration exposes
  an unresolved identity in its place.
* System: `prop_key_check` and `random_uniform`, both units, Unknown ->
  Safe (Safe +4); the card's 46 leaves (11 callees) leave their rows. The other rows naming the callees (`flb_output_set_property`,
  `flb_output_new`, `check_protocol`, `generate_chunk_name`,
  `get_input_chunk_record_count`, `metrics_append_input`,
  `flb_engine_start`, `flb_storage_quarantine_chunk`, `cb_sb_init`) lose
  those leaves and stay Unknown on others.
* No Safe -> non-Safe move and no new Unsafe on either route: every new
  declaration is borrowed-only except `strptime` (interior result),
  `fgets` (alias result), neither of whose measured callers releases the
  result.
* Corpus and slice: the pinned routes cannot run on this host; not
  predicted.

```measure-prediction
route system
move src/flb_output.c::prop_key_check Unknown -> Safe
move src/flb_scheduler.c::random_uniform Unknown -> Safe
delta Safe +4
```
