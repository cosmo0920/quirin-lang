# Array-Size Refinement Example (C Audit & Quirin Language)

This directory demonstrates Quirin's decidable array-size refinement subset
(`qcore_core::array_refinement`, formally verified in
`proof/QCore/ArrayRefinement.lean`):

- `array_bounds.c` — C audit example exercised by `qcore-c-gateway`'s
  `source_observations` pass:
  - `copy_env_value`: proves `tmp[v_len] = '\0'` in bounds via `v_len <= 0 || v_len >= sizeof(tmp)`.
  - `copy_ipv6_host`: proves `addr_buf[len] = '\0'` in bounds via unsigned `__SIZE_TYPE__` (`lo = 0`) + `len < 46`.
  - `unguarded_vsnprintf`: keeps `buf[ret] = '\0'` as `Unknown` (fail-closed) because `vsnprintf` can return `>= sizeof(buf)` on truncation.
- `refined_array.qr` — Quirin language example using `array<u8, 64>`,
  `index<64>`, and `slice<u8, s>` with branch narrowing (`if (i < len(s))`),
  emitting standalone C11 with `ARRAY_REFINEMENT_PRELUDE`.

## Running the checks

```bash
cargo test -p qcore-core --lib array_refinement
cargo test -p qcore-frontend --lib source_array_refinement
cargo test -p qcore-c-gateway --lib source_observations
```
