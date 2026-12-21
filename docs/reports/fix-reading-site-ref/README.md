# FIX-READING-SITE-REF: the scalar-reader artifact digest after the TU-scan cache

Base `704dff641`. CI on main (`9eaffdf1e`, `704dff641`) failed four tests:
`libc_reading_site_evidence` (3 of 6) and `reading_site_domain` (1 of 1),
each with `reading-site: artifact reference mismatch:
crates/qcore-c-gateway/src/legacy_condition_desugar.rs`.

## Cause

`c511bbc12` (perf: cache TU-wide scans) edited
`legacy_condition_desugar.rs`, the whole-file SHA-256 pinned as the
`scalar-reader` artifact in
[bindings.json](../libc-reading-site-evidence/bindings.json). The edit is six
lines in `recursive_local_callee`: `state.definitions` is now filled through
`legacy_c::tu_scan_cache_unit_definitions(|| unit_definitions(tokens))`. Inside an
analysis, this cache reuses one translation unit's `unit_definitions` set. The
pinned symbol `fn scalar_accessor_condition` is byte-identical. It reaches the
edited function only through `instantiate_call`'s recursive-component check.

## Semantics check

A temporary probe asserted on every cache hit that the cached set equals a
fresh `unit_definitions(tokens)` on the caller's own token stream.
`cargo test -p qcore-c-gateway --no-fail-fast` found no divergence across
5,404 tests (381 binaries). The only failures were the four pin failures above.
A second run, of `branch_condition_calls` and
`libc_reading_site_evidence`, logged 115 cache hits, all equal. The probe was
reverted. The reader's admission, its checked predicates and its capture are
unchanged.

## Pin

| Record | Artifact | Old | New |
|---|---|---|---|
| `libc-reading-site-evidence/bindings.json` | `scalar-reader` | `20de4171…04e01` | `549559d8…f2a75` |

No other committed pin names an old digest of a file that `c511bbc12`,
`9eaffdf1e` or `704dff641` touched. Old digests of `contract_consultation.rs`
are recorded in two historical census input lists
(`rust-side-contract-migration*/census*.inputs.sha256`). No test reads them, and
they keep their checkpoint. No verdict or lock changed, and nothing moved
toward `Safe`.
