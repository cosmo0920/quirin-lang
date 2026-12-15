# FQ-37: one host scope for checkout CRLF in integrity digests

Base `004c14071` · Branch `card/fq-37-checkout-crlf-digest-acceptance-unscoped` ·
Follow-up `CHECKOUT-CRLF-DIGEST-ACCEPTANCE-UNSCOPED` (retired) · Record
[platform evidence](../../development/platform-evidence.md#checkout-line-endings-and-integrity-digests)

## Increment paragraph

**FQ-37 (2026-12-15).** Commit `fa7ab464` let production integrity digests
accept a CRLF checkout of pinned LF text, Windows-only in some checks and on
every host in others, and named none of them. Five checks now share one rule,
`qcore_schemas::checkout_pinned_content`: a file's raw bytes match a pin on
every host. Only on Windows, the bytes also match when removing each CR that
immediately precedes an LF recovers the pinned content. A lone CR, a CR at the
end of the file and any CRLF off Windows are refused. The narrowing is real in
three places. The native platform matrix's historical validation record and
the outer candidate inventory accepted the CRLF translation on every host, and
now do so only on Windows. The three old line-split normalisers also accepted a
trailing CR after the last LF, which no check accepts now. The vendored Fluent
Bit units analyse exactly the content whose digest is pinned, where before the
analysed source was CRLF-normalised on every host. `platform-evidence.md`
names each check and its host scope. No tracked text file carries a CR, so no
verdict, lock or pinned digest moves.

## Check before building

`git log --oneline 004c14071 --grep CHECKOUT-CRLF-DIGEST-ACCEPTANCE-UNSCOPED`
is empty. At the base the three sites the follow-up names were as it states
(line numbers moved): `bundle.rs` `matches_checkout_digest` (Windows only),
`pinned_lifecycle.rs` `matches_checkout_digest` (Windows only) plus the
analysed source's `.replace("\r\n", "\n")` (every host), and
`native_platform_matrix.rs` `historical_validation_digest` (every host). A
search for the same normaliser (`strip_suffix(b"\r")` and `replace("\r\n"` near
a SHA-256) found two production sites added after the follow-up was measured:
`load_path_manifest.rs` `matches_pin` (Windows only) and `outer_candidates.rs`
`repository_text_digest` (every host). Both are in scope, because the
discharge asks for one rule over every relaxed integrity check. The other
`replace("\r\n"` sites are text-mode decoders (`qcore-audit` `prepare.rs`,
`quirin-audit-plugin-libevent` `audit.rs`, Python's universal-newline
reading), test helpers, or test assertions. None of them is an integrity
check. `git ls-files | xargs grep -lIU $'\r'` lists no tracked text file, so
no pinned input carries a CR.

## What changed

- `crates/qcore-schemas/src/digest.rs`, `lib.rs`: the shared rule.
  `checkout_pinned_content(bytes, expected) -> Option<Cow<[u8]>>` returns the
  content whose digest is `expected`: the raw bytes, or on Windows the bytes
  with each CR-before-LF removed. `matches_checkout_digest(bytes, expected)` and
  `checkout_digest(bytes, pinned: Fn(&str) -> bool)` are built on it.
  `checkout_digest` is the identifying digest when the pins form a set. The
  host is `cfg!(windows)`, and the private `*_on_host` functions take it as a
  parameter so both arms are tested on every host.
- `crates/qcore-contract/src/bundle.rs`: the local `matches_checkout_digest` is
  removed and the shared one imported. There is no behaviour change apart from
  refusing a trailing CR on Windows. The existing control gains the
  trailing-CR case.
- `crates/qcore-contract/src/load_path_manifest.rs`: the local `matches_pin` is
  replaced by the shared matcher, with the same change.
- `compiler/src/verifier_plugins/chunkio/pinned_lifecycle.rs`:
  `load_vendored_units` keeps each file's verified content (from
  `checkout_pinned_content`), and a unit's source is that content rather than
  a second read with every-host CRLF normalisation. The local
  `matches_checkout_digest` is removed. This also closes the window between
  the digest check and the second read.
- `crates/qcore-audit/src/native_platform_matrix.rs`:
  `historical_validation_digest(bytes, pinned)` is
  `checkout_digest(bytes, |d| d == pinned)` against the policy's pinned
  digest. Before, it was an every-host normaliser.
- `crates/qcore-audit/src/outer_candidates.rs`: `repository_text_digest` is
  `checkout_digest` against the registered `CANDIDATE_INVENTORIES` digests.
  Before, it was an every-host normaliser.
- `compiler/tests/unit/pinned_lifecycle.rs`: a CR control in
  `a_tampered_vendored_tree_is_refused`.
- `docs/development/platform-evidence.md`: a new section, "Checkout line
  endings and integrity digests", outside the preserved block. It gives the
  rule, the five checks with their host scope before and after, the controls,
  and the Python tooling left outside the rule.

No Lean model covers these byte-level integrity checks: `proof/` models no
checkout digest, and they are tooling identity checks, not gateway analysis
rules. So no theorem is added and `proof/` is unchanged.

## Controls

| Control | Where | What it shows |
|---|---|---|
| `checkout_digest_relaxes_only_the_windows_crlf_translation` | `qcore-schemas` digest tests | Both host arms on every host. Raw LF matches. The CRLF translation is refused off Windows and accepted on Windows, returning the LF bytes. A lone CR, a trailing CR, `\r` without its LF, an extra byte and `\r\r\n` are refused on both arms, and `checkout_digest` keeps their raw digest. A pin over CRLF content matches only its raw bytes. The public entry points follow `cfg!(windows)`. |
| `checkout_translation_requires_the_exact_pinned_content` (extended) | `qcore-contract` bundle tests | The trailing CR is refused. |
| `historical_digest_accepts_only_checkout_line_ending_translation` (rewritten) | `qcore-audit` native platform matrix | The CRLF record binds the pinned digest only on Windows. A lone CR or trailing CR never binds it. Before FQ-37 this test asserted that CRLF bound on every host. |
| `inventory_digest_accepts_only_checkout_line_ending_translation` (rewritten) | `qcore-audit` outer candidates | Over the shipped librdkafka inventory: the CRLF translation has the registered digest only on Windows, a lone or trailing CR never does, and an unregistered CRLF text keeps its raw digest. |
| `a_tampered_vendored_tree_is_refused` (extended) | compiler `pinned_lifecycle` | A real vendored tree with `cio_chunk.c` translated to CRLF is refused off Windows. On Windows it loads, and the unit's source is exactly the pinned LF bytes. A lone CR in that unit is refused on every host. |

Measured on Linux at the implementation commit:

| Command (through `env.sh` and `gate_slot.py build`) | Exit | Result |
|---|---|---|
| `cargo test -p qcore-schemas -p qcore-contract --lib` | 0 | 82 + 62 passed |
| `cargo test -p qcore-audit --lib -- outer_candidates native_platform_matrix` | 0 | 10 passed |
| `cargo test -p qcore-compiler --lib pinned_lifecycle` | 0 | 5 passed |
| `cargo clippy -p qcore-schemas -p qcore-contract -p qcore-audit -p qcore-compiler --all-targets -- -D warnings` | 0 | |
| the same with `--target x86_64-pc-windows-msvc --keep-going` (`CARGO_TARGET_DIR=private/win-target`) | 0 | |
| `cargo fmt --all -- --check` | 0 | |

The Windows arm of each control ran only as the host-parameterised
`*_on_host` test on Linux. No Windows run is claimed: the `cfg!(windows)`
branches of the four site controls run on Windows CI only.

## Verdict movement

None. No tracked text file carries a CR, so on Linux every check computes the
same digest as before for every tracked input. No verdict lock, vector,
contract lock, `bindings.json` pin or expected outcome changed. On Windows
the only acceptance change is the trailing-CR refusal. That is not a Git
checkout translation, so no CI checkout produces it.

## What stays open

- `CHECKOUT-CRLF-DIGEST-PYTHON-ALL-HOST` (registered): two Python tooling
  digests read CRLF as LF on every host. They are `providers/contracts.py`
  `canonical_lf_sha256`, which checks the load-path manifest's pin, and
  `scripts/call_boundary_acceptance.py` `fixtures_revision`, which is the
  fixture tree's identity. Both are generation and check tooling, not the
  Rust analysis path, and they are outside this card's three named sites. The
  platform-evidence record names them as outside the rule.

## Findings

- The follow-up undercounted. Two more production relaxations
  (`load_path_manifest.rs`, `outer_candidates.rs`) had landed after the
  measurement, one of them on every host. The record now lists five checks.
- The old line-split normaliser (`split(b'\n')`, then strip a trailing `\r`
  from each piece) also removed a CR after the last LF, because the final
  piece is stripped too. A Git checkout never produces that, so the shared
  rule removes only a CR that precedes an LF.
- `pinned_lifecycle.rs` read each unit twice, once to check its digest and
  once to analyse it, and the second read was normalised. The unit now
  analyses the verified bytes.

## Files likely to conflict

`crates/qcore-schemas/src/lib.rs` (re-export line),
`docs/development/platform-evidence.md` (appended section),
`compiler/tests/unit/pinned_lifecycle.rs`.

## Gate

Run through `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base
004c14071 --out private/gate` on `ffac57e2d` (logs under the worktree's ignored
`private/`). The plan selected 25 Rust packages (qcore-schemas reaches most of
the workspace), no Lean step and no provider gate.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | |
| fmt | 0 | |
| Clippy (`--all-targets -D warnings`) | 0 | |
| Python suite | 0 | 933 tests |
| Rust suite | not run | queued from 02:05 to 03:08 UTC behind another card's suite and a pinned-corpus audit; stopped by this card |
| reevaluation probes | not run | |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` (separate) | 0 | 663 audits |
| Windows-target Clippy on the four touched crates (separate, above) | 0 | |

The rust-suite step never started within an hour in the shared queue, so the
card stopped its own gate as its brief directs; the supervisor runs the Rust
suite on the merged tip. Targeted tests for every changed module passed (table
under Controls). The provider workspace depends on `qcore-schemas` only
through additive public functions and was not gated here.
