# LIVE-ROUTES-REBASELINE: live-route inputs on the landing host and the new landing chain

Card LIVE-ROUTES-REBASELINE (user decision 2026-12-03, "option 2": start a new
landing-baseline chain on this host). Base main `28c7684c6` (r121).

The live routes' inputs are prepared on this host under
`/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs`. Each compile
database **is the original byte for byte** once its checkout prefix is
re-spelled to the original host's. `live.json` and the four live evaluation
profiles are re-pinned to them. Every route was measured once (§5). The
landing chain break is recorded (§6). No analyzer, rule, contract,
profile-expectation or Lean change; no baseline re-recorded; `land.py
publish` not run.

## 1. How each input was originally prepared

| Route | Input (relative to `--inputs-base`) | Original route | Tool used here |
| --- | --- | --- | --- |
| corpus, twelve-home | `build/cycle19/c-gateway-wave-pin` at `66910c10` | `prepare_cycle19_clang_audit.py` (retired; `prepare clang-build` is its port), database copied unchanged into `<source>/build/` ([wave20-corpus](../archive/waves-20-39/wave20-corpus/README.md)), Cycle 19 Monkey step (`prepare monkey`), compiler `/usr/bin/clang` | `prepare clang-build` / `prepare monkey` of `2b48530ce`, `--clang /usr/bin/clang` |
| corpus, twelve-home | `build/cycle19/provider-packages-wave20` | `providers/package.py build` on the wave-20 tree `3f37cd075` | the same, exported from history |
| system | `private/w45-fb/w46-external-callee-contracts/attempt-1` at `046accf6` | `quirin-audit prepare` ([w45-fb-backlog-custody/scripts/prepare-attempt.sh](../archive/waves-40-47/w45-fb-backlog-custody/scripts/prepare-attempt.sh), run by W46 as attempt-1, 2026-09-27) | `prepare` of `2b48530ce` |
| slice | `private/w47-tail/attempt-1/prep` at `90978ac6` | `git archive` committed as one synthetic commit, then `prepare` ([w47-tail-pause-bindings/scripts/prepare-attempt.sh](../archive/waves-40-47/w47-tail-pause-bindings/scripts/prepare-attempt.sh)) | the same with `2b48530ce` |

Why `2b48530ce`: card CURRENT-RUN-DEFECTS (`a03df3cf2`, 2026-11-05) made
`prepare` also build the generated inputs (`lj_vm.S`, the LuaJIT headers, the
flex/bison outputs). The frozen inputs predate it and lack them
(MEMBER-PREPASS-ASSEMBLY-UNITS: "the corpus, system and slice routes' lj_vm.S
fails preprocessing"), so the current `prepare` would not reproduce them.
`2b48530ce`'s `prepare.rs` differs from the W46/W47 revision `c7cfb3f31` only
in the `.qcore` → `.qv` spelling of the source-rules file and one test.

Scripts (rerunnable, in order; Ubuntu clang 21.1.8, cmake 4.2.3):
[fetch-upstream.sh](scripts/fetch-upstream.sh) (public
`github.com/fluent/fluent-bit`; all three revisions present, `90978ac6`'s tree
`8d1f3cd7…` as recorded), [build-tools.sh](scripts/build-tools.sh),
[prepare-inputs.sh](scripts/prepare-inputs.sh) (steps `corpus providers system
slice`; refuses without `libsasl2`, `libcurl` or `libzstd`),
[pins.sh](scripts/pins.sh), [repin.py](scripts/repin.py),
[smoke.sh](scripts/smoke.sh); checks [census.py](scripts/census.py),
[compare_command.py](scripts/compare_command.py),
[respell_digest.py](scripts/respell_digest.py).

## 2. Host prerequisites found on the way (three preparations)

The originals were configured with Cyrus SASL, libcurl and libzstd found. All
three are optional, host-detected inputs to CMake, two of them silently
(`find_package(... QUIET)` in librdkafka). The first two preparations were
discarded and their trees deleted; their commands are in
`private/live-inputs/logs/commands-first-sasl-off.txt` and
`commands-second-no-curl-zstd.txt`.

| Preparation | Host state | corpus / system / slice entries | Missing |
| --- | --- | --- | --- |
| original | (recorded) | 1,415 / 1,419 / 1,421 | — |
| first | no `libsasl2-dev`, no `/usr/bin/clang` | 1,408 / 1,412 / 1,414 | `rdkafka_sasl_cyrus.c`, `rdkafka_sasl_oauthbearer.c`, `rdkafka_sasl_oauthbearer_oidc.c`, MSK IAM sources; `-DFLB_HAVE_KAFKA_SASL`/`_OAUTHBEARER` on every later unit; compiler spelling |
| second | user installed `libsasl2-dev`, `clang` | 1,412 / 1,416 / 1,418 | `rdhttp.c` (`WITH_CURL`), `rdkafka_sasl_oauthbearer_oidc.c` (`WITH_SSL AND WITH_CURL`), `rdkafka_zstd.c` (`WITH_ZSTD`) |
| **third (adopted)** | user installed libcurl 8.18.0 and libzstd 1.5.7 dev files | **1,415 / 1,419 / 1,421** | — |

Evidence: the original corpus database's `cJSON.c` command (committed echo
`cjson-detach-same-item/artifacts/actual-frame/production-preprocess-1/command.json`)
carries the SASL definitions and `/usr/bin/clang`; the recorded counts are in
`c-gateway-return-position` and `remaining-g01` (corpus),
`out-parameter-scalar-frame-premise` (system) and `fb-event-loop-lifetime-s3`
(slice). The third preparation's corpus census equals
`remaining-g01/compile-database-ambiguity.json`: 1,415 records, 1,244 files,
155 with several configurations (at most 17), audited roots cmetrics 33,
ctraces 17, librdkafka 94, chunkio 13, `flb_input_chunk.c` 1. The `cJSON.c`
command and the system and slice `monkey.c` commands equal the archived ones
after the prefix. No prepared tree has an `lj_vm.S`. The slice export has the
recorded SHA-256 `04a0fbee…`.

**Byte identity.** Replacing this host's prefix
`/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs` with the
original `/home/cosmo/Documents/GitHub/qcore-c` in each fresh database
([respell_digest.py](scripts/respell_digest.py)) gives exactly the pinned
digest for all four databases (corpus Fluent Bit `5e6868d9…`, corpus Monkey
`85cc9967…`, system `2475e637…`, slice `faf44675…`). The preparation differs
from the original only in where it lives.

## 3. Pins

| Input | Old pin (original host) | First (discarded) | Second (discarded) | **New pin** | Why it differs from the old pin |
| --- | --- | --- | --- | --- | --- |
| corpus Fluent Bit database | `5e6868d9…` | `ef5dc68e…` | `2642fec2…` | **`f9519d52…`** | absolute paths only (§2) |
| corpus Monkey database | `85cc9967…` | `7f65a461…` | `79bc95b7…` | **`79bc95b7…`** | absolute paths only |
| system database | `2475e637…` | `76a9106d…` | `5e78c3ed…` | **`3be66398…`** | absolute paths only |
| system `prepare.json` | `22b5156a…` | `5cc868c9…` | `d289b444…` | **`89700891…`** | argv, cwd, repository and output paths, tool host |
| slice database | `faf44675…` | `d80ee330…` | `e2a5f1a0…` | **`73a013f0…`** | absolute paths only |
| slice `prepare.json` | `cb80a291…` | `da122879…` | `3ea40202…` | **`9d2b2aca…`** | as system, and the synthetic commit (`34155955` recorded, author and date unrecorded; here `6d12f29c`, same tree `8d1f3cd7…`) |

The full new digests are in `crates/quirin-audit-plugin-measure/inputs/live.json`
and the profiles ([pins.sh](scripts/pins.sh) prints them). Re-pinned by
[repin.py](scripts/repin.py): `live.json` (four routes) and the `inputs.untracked`
digests of `eight-home`, `twelve-home`, `fluent-bit-system` and
`fluent-bit-tail-pause`. Unchanged: every selection, profile, link map, source
revision, tracked input and baseline; the frozen `cycle-19-fluent-bit` profile
(a frozen profile never moves). `evaluation_profiles.py check --history`
passes: the history policy compares tracked inputs only, so an untracked
re-pin needs no baseline move.

## 4. Host limit for publication

`quirin-audit measure`'s `rev:` sides run in a private mount namespace. This
host refuses unprivileged user namespaces
(`/proc/sys/kernel/apparmor_restrict_unprivileged_userns` = 1; `unshare -Urm
true` fails "write failed /proc/self/uid_map"), so a first smoke run with
`rev:` sides failed in its build step (`private/smoke-1`). `land.py publish`
measures `rev:` sides and cannot run here until the user allows them (a sysctl
or an AppArmor profile). The smoke run below uses directory sides instead.

## 5. Smoke run

**UNFINISHED (frozen for integration at r123).** [smoke.sh](scripts/smoke.sh)
measures two directory sides built from `git archive` trees (libevent a git
clone at `d82464a2`): `end` = `556460e31` (the old chain's end) and `main` =
`28c7684c6` (this card's original base), all four routes, over the re-pinned
inputs. Outputs stay in the worktree's `private/`.

* `private/smoke-1`: `rev:` sides; failed in the build (user namespaces, §4).
* `private/smoke-2`: `end` an archive whose libevent was not a git checkout
  (the route's submodule pin check read the enclosing worktree's `HEAD`:
  corpus and twelve-home exit 1), `main` the live worktree in place (its
  corpus and twelve-home exit 101 because `docs/agents/operations.md` changed
  during the 3 h 20 min run). System and slice finished on both sides.
* `private/smoke-3`: the corrected sides. **System and slice finished on both
  sides; corpus and twelve-home were stopped (exit 143) at the r123 freeze
  and have no figures.** [smoke-3-figures.json](smoke-3-figures.json)
  ([figures.py](scripts/figures.py), `evaluation_profiles.summarize` per route):

| Route (profile) | Side (revision) | Units S / U / Unsafe | Rows Safe / Pending / Unknown / Unsafe | Null Safe / Unknown | Against the committed baseline |
| --- | --- | --- | --- | --- | --- |
| system (fluent-bit-system) | end (`556460e31`) | 0 / 13 / 2 | 103 / 0 / 341 / 4 | 211 / 243 | **equal**, every digest |
| system | main (`28c7684c6`) | 0 / 13 / 2 | 128 / 0 / 316 / 4 | 211 / 243 | rows and digests differ |
| slice (fluent-bit-tail-pause) | end (`556460e31`) | 0 / 15 / 1 | 58 / 4 / 341 / 1 | 190 / 216 | **equal**, every digest |
| slice | main (`28c7684c6`) | 0 / 15 / 1 | 71 / 4 / 328 / 1 | 190 / 216 | rows and digests differ |
| corpus, twelve-home | both | — | — | — | not finished |

Reading: the old chain's analyzer on these inputs reproduces its committed
system and slice baselines exactly, row and null verdict digests included,
so the inputs and host contribute nothing on these routes. The `main` moves
(system +25 Safe rows, slice +13, all from Unknown; no unit status and no null
verdict moves) are analyzer changes of the landings between `556460e31` and
`28c7684c6`, not of the inputs. Rows were not attributed per landing.

**Not done:** corpus and twelve-home figures; the rebase onto the newest
origin/main and a smoke run there; re-recording the four live baselines
(user decision 2 allows it, at the rebased base); hence `land.py publish
--bootstrap` would still be refused by the profile policy today.

## 6. The new chain's records

* `docs/development/landing-publications.json` gains `chain_break`
  (`old_chain_end` `556460e31`, the decision).
* `scripts/unpublished_landings.py`: with a chain break, the new chain is the
  publications strictly descending from the old end; landings in no old-chain
  publication and in the tree of the new chain's first revision's first parent
  are "never published (between chains)"; the sentence names both chains, those
  landings, and that the chains' figures are not comparable. Without a break
  the sentence is unchanged.
* `scripts/land.py`: a publication entry records `"bootstrap": true` when the
  previous side was measured as `rev:`.
* `docs/agents/operations.md#landing-publication`: the procedure (dedicated
  clean worktree at the landed revision holding `private/baselines/`, the
  shared `--inputs-base`, release binaries first, `--bootstrap` with the
  default previous for the first run), the user-namespace host limit, and the
  baselines paragraph for user decision 2: the re-record is allowed but not
  yet done (§5), so the first publication is refused until it lands.
* `docs/STATUS.md`'s sentence regenerated (`land.py unpublished --write`).
* Tests: `scripts/tests/test_unpublished_landings.py` (`ChainBreak`, three
  tests) and `scripts/tests/test_land.py`
  (`test_a_bootstrap_publication_keeps_the_chain_break`).
