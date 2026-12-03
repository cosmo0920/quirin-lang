# LIVE-ROUTES-REBASELINE: live-route inputs on the landing host and the new landing chain

Card LIVE-ROUTES-REBASELINE (user decision 2026-12-03, "option 2": start a new
landing-baseline chain on this host). Base main `28c7684c6` (r121).

**State: stopped at the brief's fidelity condition (second time).** Every
original compile database was configured with Cyrus SASL, libcurl and libzstd
found. The user installed `libsasl2-dev` and `clang` (§2b); `libcurl` and
`libzstd` development files are still absent, so each database stays three
librdkafka units short. Nothing is re-pinned and no route was smoke-run. The
chain-break records (§4) are done and independent of the inputs.

## 1. How each input was originally prepared

| Route | Input (relative to `--inputs-base`) | Original route | Tool used here |
| --- | --- | --- | --- |
| corpus, twelve-home | `build/cycle19/c-gateway-wave-pin` at `66910c10` | `prepare_cycle19_clang_audit.py` (retired; `prepare clang-build` is its port), database copied unchanged into `<source>/build/` ([wave20-corpus](../archive/waves-20-39/wave20-corpus/README.md)), Cycle 19 Monkey step (`prepare monkey`) | `prepare clang-build` / `prepare monkey` of `2b48530ce` |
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

Scripts (rerunnable, in order): [fetch-upstream.sh](scripts/fetch-upstream.sh)
(public `github.com/fluent/fluent-bit` clone; all three revisions present,
`90978ac6`'s tree `8d1f3cd7…` as recorded), [build-tools.sh](scripts/build-tools.sh),
[prepare-inputs.sh](scripts/prepare-inputs.sh) (steps `corpus providers
system slice`; it now refuses without `libsasl2`), [pins.sh](scripts/pins.sh),
[compare_command.py](scripts/compare_command.py).

## 2. The fidelity finding

A first preparation (before the `libsasl2` refusal was added; logs and
commands in `private/live-inputs/logs/`) succeeded on every route. It
reproduces what can be checked: the slice export `export.tar` has the recorded
SHA-256 `04a0fbee…`, no prepared tree has an `lj_vm.S`, and the one archived
unit command of each original system and slice database
(`plugin-premise-decomposition/measurements/{system,slice}/time-preprocess-command.json`,
`monkey.c`) equals the fresh one after the checkout prefix. But each database
is exactly **7 entries short** of its original:

| Route | Original entries (recorded) | Fresh entries |
| --- | --- | --- |
| corpus | 1,415 (`c-gateway-return-position`, `remaining-g01`) | 1,408 |
| system | 1,419 (`out-parameter-scalar-frame-premise`) | 1,412 |
| slice | 1,421 (`fb-event-loop-lifetime-s3`) | 1,414 |

Cause: Fluent Bit's `cmake/kafka.cmake` enables SASL only when
`pkg-config libsasl2` succeeds ("libsasl2 not found - SASL authentication will
be disabled" in each configure log here). The original corpus database's
`cJSON.c` command (committed echo
`cjson-detach-same-item/artifacts/actual-frame/production-preprocess-1/command.json`)
carries `-DFLB_HAVE_KAFKA_SASL -DFLB_HAVE_KAFKA_OAUTHBEARER`, which the fresh
one lacks, and spells its compiler `/usr/bin/clang` where this host has only
`/usr/lib/llvm-21/bin/clang` (`/usr/bin/clang-21`, no `clang` package). With
SASL off, librdkafka's `rdkafka_sasl_cyrus.c`, `rdkafka_sasl_oauthbearer.c`,
`rdkafka_sasl_oauthbearer_oidc.c` and Fluent Bit's MSK IAM sources drop out,
and every unit configured after `kafka.cmake` loses the SASL definitions. This
also matches the 179-unit corpus (185 originally) CG22-CALLBACK-CANDIDATE-LINK-PREMISE
measured on this host.

### 2b. Second preparation (user installed `libsasl2-dev` and `clang`)

User decision 2026-12-03 took option A. With `libsasl2` 2.1.28 and
`/usr/bin/clang` → `clang-21` (Ubuntu clang 21.1.8), the first preparation's
`build/` and `private/` trees were deleted and `prepare-inputs.sh corpus
providers system slice` rerun (all steps exit 0; its log moved the first
run's commands to `logs/commands-first-sasl-off.txt`). The SASL definitions
are back (the slice database carries `FLB_HAVE_KAFKA_SASL` on 1,080 entries)
and the corpus `cJSON.c` command now equals the original exactly, compiler
`/usr/bin/clang` included. Each database is still **3 entries short**:

| Route | Original | Second preparation |
| --- | --- | --- |
| corpus | 1,415 | 1,412 |
| system | 1,419 | 1,416 |
| slice | 1,421 | 1,418 |

The corpus census ([census.py](scripts/census.py), the shape of
`remaining-g01/compile-database-ambiguity.json`) locates them: 1,241 files
against 1,244, and `lib/librdkafka-2.15.0/src` 91 C files against the recorded
94. The missing three are `rdhttp.c` (`WITH_CURL`),
`rdkafka_sasl_oauthbearer_oidc.c` (`WITH_SSL AND WITH_CURL`) and
`rdkafka_zstd.c` (`WITH_ZSTD`). librdkafka's CMake sets both defaults from
`find_package(CURL QUIET)` and `find_package(ZSTD QUIET)`, so nothing in the
configure log says so; this host has neither `libcurl*-dev` nor `libzstd-dev`
(no `curl/curl.h`, no `zstd.h`). The system and slice databases are short by
the same three units. `prepare-inputs.sh` now also refuses without
`pkg-config libcurl` and `libzstd`. Which libcurl flavour the original host
had (OpenSSL or GnuTLS) is not recorded; the header path is the same.

## 3. Pins (not applied)

| Input | Pinned (original host) | First preparation (SASL off) | Second (no CURL/ZSTD) |
| --- | --- | --- | --- |
| corpus Fluent Bit database | `5e6868d9…` | `ef5dc68e…` | `2642fec2…` |
| corpus Monkey database | `85cc9967…` | `7f65a461…` | `79bc95b7…` |
| system database | `2475e637…` | `76a9106d…` | `5e78c3ed…` |
| system `prepare.json` | `22b5156a…` | `5cc868c9…` | `d289b444…` |
| slice database | `faf44675…` | `d80ee330…` | `e2a5f1a0…` |
| slice `prepare.json` | `cb80a291…` | `da122879…` | `3ea40202…` |

Neither fresh column is adopted.

Even a faithful preparation differs from the pins in absolute paths (the
originals spell `/home/cosmo/Documents/GitHub/qcore-c/...`) and, for the slice,
in the synthetic commit (`34155955` recorded; author and date unrecorded, here
`6d12f29c`), and `prepare.json` records argv, cwd and repository paths.

## 4. The new chain's records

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
  default previous for the first run) and the consequence that the committed
  baselines are the old chain's, so the first new-chain publication needs the
  live baselines re-recorded on the new inputs.
* `docs/STATUS.md`'s sentence regenerated (`land.py unpublished --write`).
* Tests: `scripts/tests/test_unpublished_landings.py` (`ChainBreak`, three
  tests) and `scripts/tests/test_land.py`
  (`test_a_bootstrap_publication_keeps_the_chain_break`).
