# FQ-45: checked readings of the two backlog signedness sites

Card FQ-45 discharges follow-up FB-LEDGER-SIGNEDNESS-SITES (registered by
[FB-BACKLOG-ACCOUNTING](../fb-backlog-accounting/README.md), §1). Base
`24d4db098`. The pinned bodies are Fluent Bit `046accf6`, the revision that
card's census read. Its SHA-256 pins are re-checked here. Everything below is
a reading of the C, not a defect claim.

## Increment paragraph

**FQ-45 (2026-12-15).** The two backlog signedness sites that
FB-BACKLOG-ACCOUNTING left as premises now have checked readings against
Fluent Bit 046accf6. The first is the store-type premise P-LEDGER-STORE-TYPE.
`sb.c:317` stores `cio_chunk_get_real_size`'s `ssize_t` in a `size_t`, so
the `< 0` test at `:319` never fires. That function returns `-1` only when
the stream's type is neither memory nor file system (`cio_chunk.c:360`), and
`cio_chunk_open` returns a chunk only when one of those two branches opened a
backend (`:79-93`). So every chunk it returns is charged exactly its
backend's `size_t` size. The second site is the release requirement.
`sb_release_output_queue_space` compares its `size_t` sum with the converted
`ssize_t *required_space` (`sb.c:570`, `:575`). Its only call
(`flb_input_chunk.c:1127-1130`) passes an `ssize_t` remainder only after
testing it `> 0`. For such a requirement the comparison is exact, and so is
the remainder while the released bytes stay below `2^(w-1)`. A zero or
negative requirement would over-evict. The reading is
`scripts/signedness.py`: 79 checks at 046accf6, covering the census
digests, the cited lines and a writer census over 31 files. It still holds
at 26af7778 (53 revision-independent checks). Nine mutation controls each
fail their named check. Lean: `QCore.LedgerSignedness`, 15 audited theorems
plus three decision-vector tables (their hold and count theorems audited). The single-source vectors bind them to
the target's own `u64`/`i64` and `u32`/`i32` conversions in the gateway's
unit tests. No crate source, rule, contract or route changes, and no verdict
moves. [Report](../../reports/fq-45-fb-ledger-signedness-sites/README.md).

## 1. The store-type premise (P-LEDGER-STORE-TYPE)

| Site (046accf6) | Reading |
|---|---|
| `sb.c:299`, `:317`, `:319` | `size_t chunk_size`; `chunk_size = cio_chunk_get_real_size(target_chunk)`; `if (chunk_size < 0)` compares unsigned, so it is always false |
| `cio_chunk.h:67` | `ssize_t cio_chunk_get_real_size(...)` |
| `cio_chunk.c:336-361` | four returns, in order: `mf->buf_len` (memory), `cio_file_real_size(cf)` and `cf->fs_size` (file system), and `-1` as the last statement after the memory and file-system branches |
| `cio_memfs.h`, `cio_file.h`, `cio_file.c:576-588` | `buf_len` and `fs_size` are `size_t`; `cio_file_real_size` returns `size_t`, `0` on a failed size read |
| `cio_chunk.c:30-109` | `backend = NULL`; it is set only under `st->type == CIO_STORE_FS` (`:81`) or `== CIO_STORE_MEM` (`:85`); `if (!backend)` (`:88`) frees the chunk and returns `NULL` before `return ch` |
| `cio_stream.c:162` | `st->type = type`, copied unchecked: the type is not validated at creation, but a chunk cannot open on an unknown type |
| writer census, 31 files in `src`, `plugins`, `include`, `lib/chunkio/{src,include}` naming a chunkio chunk or stream | the only `st` store is `cio_chunk.c:68`. The only `type` store into a stream is `cio_stream.c:162`; the five others are listed by text and target other structs (`flb_storage_input`, chunk-trace limit, engine events). No chunk or stream is declared by value, none is `memcpy`'d, and each is allocated only by its constructor |
| `chunkio_compat.h:45` | `typedef SSIZE_T ssize_t` on Windows: `ssize_t` has the width of `size_t` on LLP64, as on LP64 |

So the `-1` arm is unreachable for any chunk `cio_chunk_open` returned.
The file-system and memory arms reach `chunk_size` through
`size_t -> ssize_t -> size_t`, which is the identity (`roundtrip`), sizes
above `SSIZE_MAX` included.

**Out of scope, stated:**

* Writes through `memcpy` of another type, aliasing casts, or code outside
  the scanned directories are not read. `lib/chunkio/tools/cio.c` builds a
  separate executable and is outside the scope. Memory corruption is
  P-LEDGER-ABI and trust boundary 28.
* The out-of-range `size_t -> ssize_t` conversion is implementation-defined
  in C. GCC and Clang define it modulo `2^w`.

## 2. The release requirement

| Site (046accf6) | Reading |
|---|---|
| `sb.c:525-526` | `int sb_release_output_queue_space(..., ssize_t *required_space)` |
| `sb.c:531`, `:549`, `:554` | `size_t released_space`, zeroed, then `+= chunk->size` (`sb_out_chunk.size` is `size_t`); no other write |
| `sb.c:570` | `released_space >= *required_space`: the `ssize_t` is converted to `size_t` |
| `sb.c:575` | `*required_space -= released_space`: computed in `size_t` and stored into the `ssize_t`. These two lines and the parameter are the body's only uses of `required_space` |
| `flb_input_chunk.c:1107` | `ssize_t required_space_remainder` |
| `flb_input_chunk.c:1127-1130` | the only call in the tree: `if (required_space_remainder > 0) { result = sb_release_output_queue_space(output_plugin, &required_space_remainder); }` (the other matches are the prototypes `sb.c:94`, `flb_input_chunk.c:435`, the definition and the `#else` stub `:447`) |

At the call the requirement lies in `(0, SSIZE_MAX]`. There `breaks_exact`
shows the converted comparison is the arithmetic one. `remainder_exact`
shows the stored remainder is `required - released` while the released
bytes stay below `2^(w-1)`; this physical bound is not discharged here
(P-LEDGER-PHYSICAL). The loop either covers the requirement or evicts every
chunk (`evict_covers_or_exhausts`). The precondition carries weight. With a
zero requirement the loop evicts one chunk it did not need
(`zero_required_evicts_one`). With `-1`, read as `SIZE_MAX`, it evicts
every chunk (`negative_required_evicts_all`). No caller passes either.

## 3. What changed

* `proof/QCore/LedgerSignedness.lean` (new) and
  `proof/AuditLedgerSignedness.lean`: the conversions `toU`/`toS` at modulus
  `M = 2^w`, the store-type model and the release model. The theorems:
  * `toU_ofNat`, `roundtrip`: `size_t -> ssize_t -> size_t` is the identity.
  * `toU_minus_one`: `(size_t)-1 = SIZE_MAX`.
  * `toS_lt_half`: every `ssize_t` lies below `2^(w-1)`.
  * `negative_test_dead`: `sb.c:319` never fires.
  * `unknown_type_charges_max`: an unknown type is charged `SIZE_MAX`.
  * `opened_type_known`, `opened_charge_exact`: an opened chunk is charged
    exactly.
  * `breaks_exact`, `remainder_exact`: positive requirements.
  * `zero_required_evicts_one`, `negative_required_evicts_all`: the
    counterexamples without the precondition.
  * `evict_covers_or_exhausts`.
  * `caller_precondition`, `sb_call_exact`: the caller's guard gives the
    requirement range, and at every call the comparison and remainder are
    exact.

  No `sorry`, no project axioms.
* `crates/qcore-c-gateway/tests/vectors/ledger_signedness.vectors.json`
  (new) and the generated `proof/QCore/Vectors/LedgerSignednessVectors.lean`:
  three tables, `charge` (9), `breaks` (9) and `remainder` (8), at widths 64
  and 32. Both `charge_vectors_hold` and its siblings are audited.
* `crates/qcore-c-gateway/tests/unit/ledger_signedness.rs` (new; one `mod`
  line in `tests/unit/ledger_transition.rs`, compiled into the crate's unit
  tests, so no new test binary):
  * `ledger_signedness_vectors_match_lean` evaluates each row with Rust's
    `as` conversions, the target's own modulo-`2^w` conversions.
  * `store_type_controls` is the positive control (opened types round-trip
    at both widths) and the negative one (`-1` is `SIZE_MAX`; the `< 0`
    test is false).
  * `release_requirement_controls` is the positive control (exact for
    positive requirements) and the negative ones (zero breaks at once, `-1`
    never breaks below `SIZE_MAX`, released bytes past `SSIZE_MAX` wrap the
    remainder positive).
* `scripts/signedness.py`: the checked reading; it only runs `git show` and
  `git grep` against a Fluent Bit clone. `scripts/controls.py`: the
  positive run and nine in-memory mutations, each required to exit 1 naming
  its check. Outputs: [reading-046accf6.json](artifacts/reading-046accf6.json)
  (79 checks, 0 failures, `pinned: true`),
  [reading-26af7778.json](artifacts/reading-26af7778.json) (53, 0) and
  [controls.json](artifacts/controls.json) (10 of 10 ok).
* `proof/QCore.lean` (generated).

No change under `crates/*/src` or `compiler/src`. No contract, profile,
lock, rule text or route output changes, and no verdict lock or pinned
expectation moves. `ledger_route::not_claimed` still lists "backlog charge
from a store-type -1 size: P-LEDGER-STORE-TYPE, not assumed". The route
reads whatever revision it is run on, and this reading is bound to the two
revisions above, so the route does not consume it. That is fail-closed and
needs no follow-up: no route row is conditioned on the premise.

## 4. Findings

* `cio_file_real_size` returns `0`, not `-1`, when the native size read
  fails (`cio_file.c:583-585`). The file-system arm then charges `0`. The
  fail case is in the vectors (`fs_failed_size_read`). This is a reading, not
  a defect claim.
* `sb_get_releasable_output_queue_space` (`sb.c:488-523`) has a third
  `ssize_t`/`size_t` comparison (`:517`). No caller exists at 046accf6; the
  only other mentions are its prototypes and the `#else` stub. No premise
  rests on it, so no follow-up is registered.
* `cio_stream_create` does not validate its `type` argument
  (`cio_stream.c:162`). The reading rests on `cio_chunk_open`'s backend test
  instead.

## 5. Files likely to conflict

`proof/QCore.lean` (generated: rerun `python3 scripts/gen_lean_roots.py`),
`docs/reports/INDEX.md` (generated), and the single `mod` line added after
`append_region` in `crates/qcore-c-gateway/tests/unit/ledger_transition.rs`.

## 6. Gate

Run through `sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh`
and `scripts/gate_slot.py` (Ubuntu clang 21, Lean 4.35.0). Logs are in this
worktree's `private/`.

| Step | Command | Exit | Counts / log |
|---|---|---|---|
| targeted Lean | `gate_lean.py --module QCore.LedgerSignedness --module QCore.Vectors.LedgerSignednessVectors --audit AuditLedgerSignedness.lean` | 0 | 2 targets, 1 audit; `private/lean-targeted.log` |
| targeted Rust | `cargo test -p qcore-c-gateway --lib -- ledger_transition::tests::signedness` | 0 | 3 passed; `private/targeted/rust.log` |
| reading | `scripts/signedness.py <clone> 046accf6` / `26af7778` | 0 / 0 | 79 / 53 checks, 0 failures |
| controls | `scripts/controls.py <clone> private/controls` | 0 | 10 of 10 ok |
| vectors | `gen_decision_vectors.py --check` | 0 | 32 files |
| Windows Clippy | `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --lib --profile test -- -D warnings` | 0 | `private/targeted/clippy-windows.log` |
| LLP64 scan | `llp64_fixture_scan.py --stdin` over the card's test paths | 0 | 0 counted |

Scoped gate (`gate_scope.py --base 24d4db098 --out private/gate`), on
`9c2aa60dd` (code tip `e58fbfc9a`): submodules, fmt, the five Clippy steps
(`qcore-audit`, `qcore-compiler`, `qcore-verification`,
`quirin-audit-plugin-measure`, `qcore-c-gateway` lib) exit 0; Lean (all,
because `proof/QCore.lean` changed) **669 audits**, exit 0; Python **933
tests**, OK. The rust-suite step (14 test targets, including the gateway lib)
did not start: it waited about 40 minutes in the shared audit queue behind
three other rust-suites and an audit, so the run was stopped (exit 143) as
the brief directs. The supervisor runs the Rust suite on the merged tip. The
gateway unit tests this card adds pass in the targeted run above.

The first attempt (`private/gate-attempt1/`, on `90af4c0f0`) failed one
Python test, `test_decision_vectors.test_every_vector_file_is_audited_in_lean`:
the audit lacked the three `*_vectors_count` theorems. `e58fbfc9a` adds
them; that run was stopped before its rust-suite.
