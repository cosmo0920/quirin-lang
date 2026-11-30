# C-IDENTITY-SITES-AFTER-UNBALANCED-BODY: prediction

Frozen before any tip measurement. Measurement base `0da0e95c9`; the card
branch merges the W44-CALLEE-NO-CORPUS-BODY tip `83f77026c` on top of it, so
W44's measured moves are part of base → tip and are listed as W44's. The
merged base `83f77026c` is measured too, to separate this card's moves.

**Disclosure.** The scanner fix (`crates/qcore-audit/src/c_identity.rs`), the
`flb_config_prop_get` declaration and its fixtures, and the re-pinned locks
were drafted in the worktree before this file was committed. They were run
only through the unit tests, the fixtures, `providers/contracts.py sync`,
`quirin-audit pin` / `pin --check` (logs under `probe/`) and the ignored probe
test. No tip measurement was taken.

## Probe (committed: `probe/`)

* The Rust `structure()` marks 62 files unbalanced (Fluent Bit 046accf6: 56;
  `third_party/libevent`: 6). Under the union of the 722 pinned names the
  pre-card scan skipped five definitions: `onig_region_free`, `onig_match`,
  `onig_search` (`lib/onigmo/regexec.c`), `XXH64_finalize`
  (`lib/zstd-1.5.7/lib/common/xxhash.h`) and `flb_config_set_program_name`
  (`src/flb_config.c`). Every column-0 spelling of a pinned name in those
  files has a site under the fixed scanner (`scripts/unbalanced_probe.py`).
* Base `pin --check` at 046accf6: fluent-bit 3 not in force
  (`flb_config_set_program_name`, `flb_tail_config_destroy`,
  `flb_tail_file_remove`), libevent 1 (`mk_vhost_set`, tip unresolved), all
  other crates, bounds and outer locks 0; onigmo 9/9 in force.

## Predicted identity and in-force changes

* `onig_match`, `onig_region_free`, `onig_search`: gain their
  `regexec.c` definition (body run to the end of the file); out of force
  under the fixed scanner until re-pinned, re-pinned at 046accf6.
* `XXH64_finalize`: gains `lib/zstd-1.5.7/lib/common/xxhash.h`; re-pinned at
  046accf6; at 66910c10 it is in force through the 046accf6 identity.
* `flb_config_set_program_name`: back in force at 046accf6 without a re-pin
  (its recorded identity, reviewed at 046accf6, is the full site set the
  fixed scanner reads).
* `flb_config_prop_get`: declared and pinned; `flb_config_set_property`
  stays in force.

## Predicted moves

* No unit of either route calls Onigmo through a user load path's contract
  in a way that changes: no move from the onigmo re-pin. `XXH64_finalize`
  is in force at base and at tip: no move.
* `flb_config_prop_get`: its measured callers pass a member address
  (`&ins->properties`), which the derived-result binding refuses
  (`derived result ... from an unmodeled base expression`, fixture
  `prop_get_over_a_member_address_is_refused_not_safe`): system
  `flb_output_get_property` (both units) stays Unknown, its leaf changes
  from the uncontracted call to that refusal; the same on opt-in for
  `flb_output_get_property` / `flb_input_get_property` where analysed.
  Callers over a place (`flb_kafka_conf_create`,
  `flb_http_client_debug.c`) lose the uncontracted leaf and keep others.
* `flb_config_set_program_name` back in force: its one caller
  (`src/fluent-bit.c::flb_main`) keeps other refusals; leaf change only.
* So this card predicts no status move of its own on either route. Base →
  tip carries W44's measured moves only: opt-in `rd_kafka_timers_interrupt`,
  `mk_user_undo_uidgid`, `mk_utils_gmt2utime`, `tls_pread` Unknown → Safe
  (Safe +4); system below (Safe +6). No Safe lost, no Unsafe added.
* Pinned routes (`measure --declared`): cannot run on this host; not
  predicted.

```measure-prediction
route system
move src/flb_output.c::prop_key_check Unknown -> Safe
move src/flb_scheduler.c::random_uniform Unknown -> Safe
move src/flb_scheduler.c::backoff_full_jitter Unknown -> Safe
delta Safe +6
```
