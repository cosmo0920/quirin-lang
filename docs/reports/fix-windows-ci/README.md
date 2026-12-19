# FIX-WINDOWS-CI: three Windows-only test failures on main since `243d6bb1b`

Base `cc728c2c9`. The `windows (msvc-clang-analysis-1)` and
`windows (msvc-clang-analysis-2)` jobs of `.github/workflows/ci.yml`
(`windows-2022`, MSVC, explicit Clang) have failed on every main run since
`243d6bb1b`. The CI annotations name three failing tests. This card was done
on a Linux host with no Windows runner. Each failure was reproduced or
explained there, and no Windows pass is claimed. Only the next Windows run
on main can confirm these fixes.

## Failures

| Failure | Cause | Fix |
|---|---|---|
| shard 2, `qcore-c-gateway` `retry_lifetime::verdict_lock_matches`: 51 `source_sha256` mismatches | Not line endings: `verdict_lock::canonical_lf_sha256` already maps CRLF to LF. The suite's fixtures start with `host_abi::size_t_declaration!()`, which is `cfg(windows)`-branched (`typedef unsigned long long size_t;` on Windows, `typedef unsigned long size_t;` elsewhere). So every recorded case text, and its hash, differs per host. It is the only one of the 66 locked suites that includes `host_abi` | `record()` hashes the case text with that one line in its LP64 spelling (`lp64_locked_text`). On an LP64 host this is the analysed text unchanged, so the lock is unchanged. The analysed text still carries the host spelling: this route's lexical ABI reader does not expand `__SIZE_TYPE__`. Switching the fixture to `model_types!(size_t)` was tried and withdrew `p_malloc` (`abi-unreadable-declaration`) in 11 tests, so it was reverted |
| shard 1, `qcore-audit` lib `no_build::tests::quoting_round_trips_through_the_compile_record_reader`: `unterminated quoting in compile command` | The writer, `no_build::shell_quote`, escapes a single quote as POSIX `'\''`. On Windows, `compile_db::shell_words` keeps an unquoted backslash as a path character (`cbf782f27`), so the `'` after it opens a new quote that never closes. Any synthetic no-build compile record with a `'` in a word (an include path such as `C:\Users\O'Brien\...`) was therefore unreadable on Windows. The reader is right for real Windows records: they spell paths with unquoted backslashes, which is why `cbf782f27` changed it | The writer spells a single quote as `'"'"'`. That reads back under both of the reader's backslash rules and is still a valid POSIX shell word. The reader's rule is now a parameter (`shell_words_with(command, windows_backslashes)`), and `shell_words` passes `cfg!(windows)`, so behaviour is unchanged on each host. The round-trip test now runs both rules on every host and adds a Windows path with a `'`, a UNC path, and `$`/`` ` `` |
| shard 1, `qcore-c-gateway` `member_effect_summary::a_custody_store_into_a_formal_member_is_named_and_stays_unknown`: `setnew` is `Safe` on Windows where the test expected `Unknown` | The test's `cfg!(windows)` arm expected the libc `malloc` contract to be withdrawn because the UCRT's `malloc` declaration was unreadable. `243d6bb1b` deliberately made it readable: it strips `__declspec(dllimport)`, `__declspec(allocator)` and `__declspec(restrict)` and reads `__cdecl`. `size_t` is UCRT's `unsigned __int64`, composed with Clang's implicit `size_t` by `canonical_int64_target`. The contract therefore binds at its real 64-bit width, and `setnew` gets the same verdict as on Linux (rule 38k, premise `mes_caller_slot`). It is not a mis-sized type, plain `long` or `__stdcall` path: the fixture uses `__SIZE_TYPE__` and the hosted `<stdlib.h>` | The stale Windows arm is removed: `setnew` is `Safe` on every host, as Linux already pinned. **FLAG** below. A new test, `the_ucrt_malloc_declaration_binds_only_at_its_llp64_width`, runs under an explicit `x86_64-pc-windows-msvc` target on every host. It pins the UCRT-preprocessed declaration as `Safe`, plus four fail-closed controls that must stay `Unknown`: `unsigned long` (32 bits under LLP64) gives `abi-parameter-type-disagreement`, and the same with `__cdecl` gives `abi-unreadable-declaration`; an unknown `__declspec(safebuffers)` and a doubled `__cdecl` both give `abi-unreadable-declaration` |

## Fail-closed check

- **FLAG, a Windows expectation moves toward `Safe`:**
  `member_effect_summary` `setnew` goes from `Unknown`
  (`abi-unreadable-declaration`) to `Safe` on Windows. This was not caused
  by this card. CI observed it once `243d6bb1b` admitted the UCRT
  declaration, and this card brings the test into line. Linux has pinned
  `Safe` for the same body and contract since MEMBER-EFFECT-STORES. The
  new LLP64 test shows that the admission binds only at the correct width
  and refuses unknown specifiers. Reverting the `member_effect_summary.rs`
  hunk would restore the old expectation, but CI would fail again unless
  `243d6bb1b`'s admission is also withdrawn.
- No analysis code changed. The verdict lock of `retry_lifetime` is
  byte-unchanged. The quoting change touches only the synthetic records'
  spelling of a `'`. Lean parity is not engaged.

## Reproduction on Linux

- **`retry_lifetime`**: simulated with `host_abi`'s Windows spelling forced
  on (a scratch edit, reverted) and `QCORE_CLANG` pointing at a wrapper that
  adds `--target=x86_64-pc-windows-msvc`. On the base, `verdict_lock_matches`
  failed with exactly CI's 51 differences. With the fix, all 31 tests pass.
- **Quoting**: `shell_words_with(.., true)` is the Windows reader. On the
  base, the round trip fails under it with CI's message.
- **`member_effect_summary`**: the UCRT declaration under the MSVC target,
  stated in the fixture, reproduces Windows' `Safe`. The hosted UCRT headers
  are not on this host, so the test's `#include <stdlib.h>` arm cannot run
  under the MSVC target here.

## Not confirmed without a Windows host

- The CI annotation files named in the brief (`private/winci/`) were not
  present in this checkout. The three failures above come from the brief's
  description of them. The annotation list may have been truncated, so other
  Windows-only failures may exist.
- No other test has a `cfg!(windows)` arm that expects the UCRT withdrawal.
  However, a test that asserts a non-`Safe` verdict on all hosts, with a
  hosted `<stdlib.h>`, could have relied on the UCRT withdrawal on Windows
  without saying so. If one exists, it would now fail only on Windows.
- `compile_db::shell_words` on Windows reads POSIX quoting with literal
  unquoted backslashes; it does not implement `CommandLineToArgvW`. Inside
  double quotes it still collapses `\\` to `\`, so a quoted UNC path
  `"\\server\share"` becomes `\server\share`. A `'` in an unquoted Windows
  path still opens a quote: this is refused when unbalanced, and words are
  merged when two appear. `compile_options.rs` pins the double-quote reading
  on every host, so both are left as they are and recorded here.
