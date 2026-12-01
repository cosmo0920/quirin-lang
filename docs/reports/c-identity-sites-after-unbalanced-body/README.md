# C-IDENTITY-SITES-AFTER-UNBALANCED-BODY

User decision 2026-11-30 ("launch them all"). Base `0da0e95c9`
(integrate/r101) with the W44-CALLEE-NO-CORPUS-BODY tip `83f77026c` merged
(its declarations are in this branch; it lands first as r110). Fluent Bit
`046accf6`. Follow-up found by ONIGMO-PROVIDER-PLUGIN and amended by W44.

## 1. The defect

`crates/qcore-audit/src/c_identity.rs` `file_sites` records the top-level
declaration and definition sites of the wanted names in one file. In a file
whose conditional groups close a brace opened before the group (`structure`'s
`unbalanced`), every body is digested to the end of the file, which covers
more text (fail-closed); but the scan then resumed at `body_end + 1`, the end
of the file, so no later site of a wanted name in that file was visited. An
unclosed parameter list did the same (`break`). Two consequences:

* a later function's body was not part of its identity, so a change to it
  left its pin in force (C06.2's guarantee broken): `onig_region_free`,
  `onig_match`, `onig_search` were recorded with their `onigmo.h` declaration
  only;
* a function's sites depended on which other names were wanted. Pinning a
  name defined earlier in the same file removed a later function's
  definition from the scan, so a recorded identity stopped matching: W44's
  `flb_config_prop_get` (:777) took `flb_config_set_property` (:855) out of
  force, and `flb_config_set_program_name` (:957) was already out of force
  at base for the same reason (its identity was recorded before
  `flb_config_set_property`, defined earlier in the file, was pinned).

## 2. Probe (`probe/`, committed first)

The ignored unit test `c_identity::tests::probe_sites_after_a_run_to_end_digest`
runs the scanner's own `structure()` over the two trees this host has (the
prepared Fluent Bit checkout's `HEAD` blobs and `third_party/libevent`) with
the 722 names any shipped lock pins (contracts, bounds, outer locks), and marks
each site the pre-card scan skipped (it stopped after a file's first
run-to-end site). ONIGMO's `evidence/conditional_balance.py` does not treat
`extern "C" {` as transparent and flags 502 files, so it is not used to pick
files. Result ([probe/unbalanced-files.json](probe/unbalanced-files.json)):

| Tree | Unbalanced files | With a pinned name's site | Sites skipped before the card |
|---|---|---|---|
| Fluent Bit 046accf6 | 56 | 5 | 5 |
| third_party/libevent d82464a2 | 6 | 0 | 0 |

| File | Pinned names with sites | Skipped (definition) |
|---|---|---|
| `lib/onigmo/regexec.c` | `onig_region_new`, `onig_region_free`, `onig_match`, `onig_search` | `onig_region_free`, `onig_match`, `onig_search` |
| `lib/zstd-1.5.7/lib/common/xxhash.h` | `XXH32_finalize`, `XXH64_finalize` | `XXH64_finalize` |
| `src/flb_config.c` | `flb_config_set_property`, `flb_config_set_program_name` | `flb_config_set_program_name` |
| `plugins/in_tail/tail_file.c` | `flb_tail_file_remove` | none |
| `lib/librdkafka-2.15.0/src/rdkafka.h` | 46 declarations | none |

`scripts/unbalanced_probe.py` cross-checks that every column-0 spelling of a
pinned name in these files has a site under the fixed scanner (exit 0): the
per-group depth hides no later top-level site in these trees.

`pin --check` at base ([probe/base-pin-check.txt](probe/base-pin-check.txt),
[probe/base-pin-check-66910c10.txt](probe/base-pin-check-66910c10.txt)):
at 046accf6 fluent-bit 115 in force / 3 not (`flb_config_set_program_name`,
`flb_tail_config_destroy`, `flb_tail_file_remove`), libevent 1 not
(`mk_vhost_set`, tip unresolved: the `monkey` repository is absent), every
other crate, every bounds and outer lock and the user crates (onigmo 9/9)
fully in force; `pin --verify-contracts` exits 0 for both load paths. At
66910c10 (readable from the prepared checkout's object store) fluent-bit has
4 not in force, `flb_config_set_program_name` among them.

## 3. The fix

`file_sites` now calls `scan_sites`, which returns each site with its token
index and whether its digest runs to the end of the file. After a body whose
close is not trusted, the scan resumes at the token after the opening brace
(not after the end of the file); after an unclosed parameter list, at the next
token. Tokens inside such a body have nonzero depth in the structure, so only
a later top-level spelling is a site, and it gets its own digest: for a
definition, its own body run to the end of the file (the fail-closed reading
in that file). No digest covers less text than before; a balanced body still
resumes after its close. Unit tests
`a_later_site_after_an_unbalanced_body_is_still_recorded` (later declaration
and definition recorded; a name's sites equal whether or not the earlier name
is wanted; a change in the later body changes its digest) and
`a_later_site_after_an_unclosed_parameter_list_is_still_recorded`.

**Rule.** No numbered rule owns the scanner; its authority is contract spec
C06.2 ("Reviewed site identities"), amended in place, and the module
documentation. Rule 118 is not used.

**Lean.** `QCore.IdentitySiteScan` (audit `proof/AuditIdentitySiteScan.lean`,
standard axioms only): `the_walk_records_every_site` (when no jump passes over
a top-level position, the walk records exactly the top-level wanted
positions), `a_names_sites_do_not_depend_on_the_other_names`,
`jumping_to_the_end_loses_a_later_site` (the pre-card walk on a witness) and
`resuming_inside_the_body_keeps_the_later_site`. Which positions are
top-level (the ctags depth) is a premise, as `W45-REVISION-SCANNER-LEXICAL`
records.

## 4. Re-pin and in-force changes

`pin --check` with the fixed scanner before any re-pin
([probe/fix-before-repin-pin-check.txt](probe/fix-before-repin-pin-check.txt)):
`XXH64_finalize`, `onig_match`, `onig_region_free`, `onig_search` go out of
force (`source-changed`); `flb_config_set_program_name` comes back. Re-pinned
at 046accf6 by `scripts/repin.sh` ([probe/repin.log](probe/repin.log)):

| Function | Crate | Identity change | In force |
|---|---|---|---|
| `XXH64_finalize` | qcore-provider-librdkafka | new identity at 046accf6 adds `lib/zstd-1.5.7/lib/common/xxhash.h` (definition, body to end of file); the old identity keeps 66910c10 only | 046accf6 yes; 66910c10 yes, through the 046accf6 identity (same sites) |
| `onig_match`, `onig_region_free`, `onig_search` | quirin-provider-onigmo (user crate) | each adds its `lib/onigmo/regexec.c` definition (body to end of file); version probe as ONIGMO did (the four prepared commands of `src/flb_regex.c` and `src/flb_router.c`) | 046accf6 yes (only revision recorded) |
| `flb_config_set_program_name` | quirin-provider-fluent-bit | none: its recorded identity (046accf6, 34155955, 66910c10) is now what the scanner reads | back in force at 046accf6 and 66910c10 |
| `flb_config_set_property` | quirin-provider-fluent-bit | none | stays in force with `flb_config_prop_get` pinned |
| `flb_config_prop_get` | quirin-provider-fluent-bit | new pin at 046accf6 | 046accf6; 66910c10 through the 046accf6 identity |

After the re-pin ([probe/tip-pin-check.txt](probe/tip-pin-check.txt),
[probe/tip-pin-check-66910c10.txt](probe/tip-pin-check-66910c10.txt)):
fluent-bit 117 / 2 not in force (`flb_tail_config_destroy`,
`flb_tail_file_remove`: reviewed only at 34155955 and 90978ac6, unrelated to
this card), libevent unchanged, onigmo 9/9, bounds and outer locks
unchanged, `--verify-contracts` 0. No other identity changed: every other
pinned name's sites are byte-identical under both scanners (the bounds and
outer checks and every other crate are unchanged). The onigmo lock's
`library_versions.onigmo.header` records this host's prepared tree path.

## 5. `flb_config_prop_get`

Declared in `fluent_bit/scalar_helpers.qv` (own section, appended), W44's
reading: `resource_borrowed(key)`, `resource_borrowed(list)`,
`resource_return_borrowed_from(list, nullable)` (`src/flb_config.c:777-780`
returns `flb_kv_get_key_value(key, list)`, an element's `val` or NULL).
Fixtures `crates/qcore-c-gateway/tests/cfl_mpack_external_declarations/c_identity_unbalanced_body.rs`:
calls over a list place are Safe; without the section they are uncontracted;
releasing the result is never Safe; the measured shape
`return flb_config_prop_get(key, &ins->properties);` is refused at the
derived-result binding (`derived result of flb_config_prop_get from an
unmodeled base expression`: a member address is not read as a base,
W43-LIBC-RESULT-ALIAS), so `flb_output_get_property` and
`flb_input_get_property` stay Unknown on that refusal. W44's "blocked alone"
count for this callee was an upper bound.

## 6. Measurement

Each side is a `git archive` of its revision with its own release
`quirin-audit` (`scripts/run.sh`, W44's with this worktree), over the prepared
inputs `private/fb-046accf6`: opt-in `current --monkey-linked`
(`scripts/opt-in-current.sh`) and fluent-bit-system (`scripts/system.sh`).
Sides: base `0da0e95c9`, W44-merged base `83f77026c`, tip `728a7f033`. Every
run exits 0; report and binary digests in
[artifacts/digests.sha256](artifacts/digests.sha256) (raw reports in
`private/m/`).

| Route | base 0da0e95c9 | merged base 83f77026c | tip 728a7f033 |
|---|---|---|---|
| opt-in current (Safe / Pending / Unknown / Unsafe) | 1,223 / 2 / 3,572 / 7 | 1,227 / 2 / 3,568 / 7 | 1,227 / 2 / 3,568 / 7 |
| fluent-bit-system | 126 / 0 / 318 / 4 | 132 / 0 / 312 / 4 | 132 / 0 / 312 / 4 |

Moved rows base → tip, all W44's (merged in), none this card's:
opt-in `rd_kafka_timers_interrupt`, `mk_user_undo_uidgid`,
`mk_utils_gmt2utime`, `tls_pread` Unknown → Safe
([artifacts/optin-moved-base-tip.jsonl](artifacts/optin-moved-base-tip.jsonl));
system `prop_key_check`, `random_uniform`, `backoff_full_jitter`, each in both
units, Unknown → Safe
([artifacts/system-moved-base-tip.jsonl](artifacts/system-moved-base-tip.jsonl)).
W44's report justifies each (their only base leaves were calls to the callees
it declared, or to the now-Safe static `random_uniform`). Merged base → tip:
no status move on either route. Opt-in: no row's leaves change at all (no
analysed row has a `flb_config_prop_get` or `flb_config_set_program_name`
leaf on this route). System: the two `flb_output_get_property` rows (static
and shared unit) stay Unknown, their leaf changing from `call to uncontracted
function flb_config_prop_get` to `derived result of flb_config_prop_get from
an unmodeled base expression`
([artifacts/system-changed-w44-tip.txt](artifacts/system-changed-w44-tip.txt)).
No Safe lost, no Unsafe added, no contract-pin-mismatch leaf on either route
at either side: no measured unit reaches a function whose in-force state the
card changed except through those two rows.

**Prediction against measured** ([PREDICTION.md](PREDICTION.md)): opt-in +4
and system +6, all predicted moves present, no unpredicted move, no missing
move; the `flb_output_get_property` leaf change as predicted. The pinned
routes (`quirin-audit measure --declared`) cannot run on this host (no
pinned-route inputs); nothing is recorded for them.

## 7. Gate

Scoped gate on `728a7f033`: `sh private/toolchain/env.sh python3
scripts/gate_scope.py --base 0da0e95c9 --out <worktree>/private/gate`
(`gate.json` `ok: false`, logs under the worktree's `private/gate/`).

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy (7 targets) | 0 | |
| rust-suite | 0 | 297 units, 5,314 passed, 0 failed, 12 ignored |
| probes (reevaluation probe, follow-up) | 0 | |
| lean | 0 | 553 audits |
| python | 1 | 834 tests, 1 failure (base, below) |
| provider package build / verify-all / verify | 0 | |
| provider-test | 101 | 85 passed, 1 failed (this card's, below); cargo stopped after it |
| provider-fmt, provider-clippy | 0 | |

* **python, base failure (not this card's):**
  `test_build_matrix_sections.CommittedMatrixIsSelfConsistent.test_each_derived_dimension_matches_the_section_it_counts`
  (`dimensions.named_followups is 1166 against a named_followups of 1168`)
  fails identically on `git archive` trees of `0da0e95c9` and `83f77026c`;
  this card does not touch the matrix. Not fixed here.
* **provider-test, this card's:** `quirin-provider-onigmo/tests/user_crate.rs`
  `the_crate_is_on_the_user_load_path_only` still asserted that the three
  `regexec.c` functions were pinned without a definition ("this assertion
  moves when the scanner is repaired"). Moved in `2247fa95b`: every pinned
  onigmo function now carries its `lib/onigmo/` definition. Rerun through
  `scripts/gate_slot.py rust-suite --close-builds -- cargo test
  --manifest-path providers/Cargo.toml --workspace --locked --offline
  --no-fail-fast`: exit 0, 54 summaries, 188 passed, 0 failed, 1 ignored
  (`private/provider-test-rerun.log`); `cargo fmt --check` on the provider
  workspace exits 0.
* `llp64_fixture_scan.py --stdin` over the branch's test paths: exit 0.
  `check_report_hygiene.py`: pass. `apply_amendments.py --check
  --profiles-base 0da0e95c9`: exit 0. `gen_rule_docs.py`,
  `gen_lean_roots.py`, `build_docs_index.py --check`: no further change.

## 8. Follow-ons

* The derived-result binding refuses a member-address base
  (`&ins->properties`), which is what keeps `flb_output_get_property` and
  `flb_input_get_property` Unknown with `flb_config_prop_get` declared; the
  same gap as `DERIVED-BASE-CAST-READING` (cast bases), not registered
  separately: it is amended there.
* `XXH64_finalize` keeps its pre-card identity reviewed at 66910c10 only; under
  the fixed scanner it can never match again (it lacks the zstd
  definition). It is harmless (66910c10 is in force through the 046accf6
  identity), and a re-pin from a 66910c10 checkout would replace it; `pin`
  records only `HEAD`, so this card did not.
* `W45-REVISION-SCANNER-LEXICAL` stands: which positions are top-level is
  still the per-group (ctags) reading; the probe found no hidden later site in
  the trees this host has.
