# RUST-SIDE-CONTRACT-MIGRATION phase 3: plan and prediction

Committed after the probe (`dde5a26fc`, [`probe.json`](probe.json)) and
before the semantic commit. Base: `49f268f62` (main, integrate/r104), with
phase 2 (`f08779787`, queued as r107) merged in.

## Plan

Every item moves to a provider `.qv` (destination (i)); none is retired to
the testing-only crate.

| item (census group, hits) | Rust at base | destination | reader |
|---|---|---|---|
| `__errno_location` non-null (A, 1) | `null_deref::ast::is_errno_location` (`__errno_location`, `__error`, `_errno`, `__errno`) | quirin-provider-libc's new bounds module `libc/null_deref.qv`: `nonnull_result()` under `requires bounds_revision(flexible);`, listed in libc's `bounds-contracts.lock` | rule 14u's declared-result path; the loader's flexible scope admits one `nonnull_result()` alone |
| zero-filled allocation (B, 2) | `constructed_state::ZEROING_ALLOCATORS` | literal facts `result_zero_filled == 1`: `calloc` in libc's `libc/zero_filled.qv`, `rd_calloc` in qcore-provider-librdkafka's `librdkafka/zero_filled.qv` | `qcore_contract::literal_facts` (new, generic, total or refused), bound together by rule 14e's body check |
| descriptor close (B, 1) | `statement_step`'s `callee == "close"` | literal fact `closes_descriptor_argument == 0` on `close` in libc's `libc/descriptor_close.qv` | the same reader, by rule 38c's statement step |
| byte writers (B, 56) | seven lists | reconciled only ([`probe.json`](probe.json) `byte_writers`); not moved this round | none |

The three non-glibc spellings of the `errno` accessor (`__error`, `_errno`,
`__errno`) are no libc name of `libc-names.txt`, so no provider can declare
them. Their Rust reading goes with `__errno_location`'s: a call of one now
reads as any undeclared call (fail-closed). No audited unit uses them.

## Prediction

Each move restates a fact the Rust source held, for exactly the same names
(the non-glibc spellings aside), so no verdict row can move.

- `__errno_location`: on a route that selects the null property, a check
  proved by the name (`result:c11-7.5p2-errno:__errno_location`) is proved
  by the declaration instead (`result:declared-result:__errno_location`).
  The declaration is in force there: it is in libc's bounds view, listed in
  the lock, and no audited unit defines the function. The null fold gains a
  `__errno_location` result entry, standing `declared-assumption` (no body).
  Only labels change, and no verdict.
- `calloc` and `rd_calloc`: rule 14e validates exactly the bodies it did.
- `close`: rule 38c reads exactly the statements it did.

```measure-prediction
route corpus
none
route system
none
route slice
none
```

**Parity runs** (Fluent Bit `046accf6`; base `49f268f62` and the tip, each
built from its own `git archive` tree):

- opt-in `current --monkey-linked`: same rows and statuses.
- fluent-bit-system (null and outer projections on): same rows and statuses.
  The null rows have the same verdicts. Each check's proofs differ only by
  that one label.
- fluent-bit-system with rules 44/48 selected: the same.

Any other difference stops the item.
