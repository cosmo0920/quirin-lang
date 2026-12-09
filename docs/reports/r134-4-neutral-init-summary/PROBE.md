# R134-4 probe notes (base `7d7f585b2`)

Probe run on base `7d7f585b2ba26fed6e52f8a8e599d289f6f8dfc9` against Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e` (`src/flb_json.c`).

## Narrowest command for `src/flb_json.c`

`quirin-audit current` with a single-file selection (`src/flb_json.c`, group
`fluent-bit-core-throttle`) and `--function-linker` runs in ~44 s on this host
without invoking the full `fluent-bit-system` route:

```sh
target/release/quirin-audit current \
  --checkout /home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source \
  --profile-directory contract/profiles/fluent-bit \
  --compile-database /home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-production/compile_commands.json \
  --monkey-database /home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/monkey/monkey-build/compile_commands.json \
  --monkey-linked \
  --monkey-source-report private/probe-base/monkey-source.json \
  --report private/probe-base/resource-diagnostics.json \
  --selection private/probe-base/flb-json-selection.json \
  --contract-manifest cycle19-resource-contracts.json \
  --function-linker private/probe-base/function-fragments \
  --verbose
```

Note: `cycle19-resource-contracts.json` omits `quirin-provider-yyjson` (which
is loaded in `core-library-providers.json` via `user-crates-load-path.json`),
so this slice reports `Safe=10 Pending=0 Unknown=51 Unsafe=0` (differing from
`Safe=11 Unknown=50` only on `flb_json_tree_destroy` calling `yyjson_doc_free`).
Reading `providers/quirin-provider-yyjson/contracts/yyjson/doc.qv` and
`mut_doc.qv` directly shows `yyjson_read_opts`, `yyjson_write_opts`,
`yyjson_mut_doc_new` and `yyjson_mut_write_opts` all carry
`requires resource_literal_argument(alc[_ptr], 0)`.

## Observed verdicts at base `7d7f585b2`

- **`flb_json_yyjson_init_alc`** (`src/flb_json.c:133-139`): **`Safe`**, 0 diagnostics.
  Its body writes only function designators (`flb_json_yyjson_malloc`,
  `flb_json_yyjson_realloc`, `flb_json_yyjson_free`) and `NULL` into fields of
  formal `allocator`. CG11 (rule 10v) admits all four stores; the W4 summary
  gate (`legacy_summary.rs:1915`, `has_pointer_store` and not
  `member_store_retention::summary_admits`) withholds its summary.
- **`flb_json_tree_read`** (`src/flb_json.c:1883-1897`): **`Unknown`**:
  - `call to uncontracted function \`flb_json_yyjson_init_alc\`` (at `:1891`)
  - `call to uncontracted function \`yyjson_read_opts\`` (at `:1893`; under
    `quirin-provider-yyjson` this call also fails `resource_literal_argument`
    for both `flg` and `alc_ptr == &allocator`).
- **`render_msgpack_document_yyjson`** (`src/flb_json.c:653-687`): **`Unknown`**:
  - `call to uncontracted function \`flb_json_yyjson_init_alc\`` (at `:663`)
  - plus `yyjson_mut_doc_new`, `msgpack_to_yyjson_mut`, `yyjson_mut_doc_free`,
    `yyjson_mut_doc_set_root` (`retention-undecided`), `yyjson_mut_write_opts`.
- **`render_mutable_document_yyjson`** (`src/flb_json.c:689-725`): **`Unknown`**:
  - `call to uncontracted function \`flb_json_yyjson_init_alc\`` (at `:703`)
  - plus `yyjson_mut_doc_new`, `mutable_to_yyjson_mut`, `yyjson_mut_doc_free`,
    `yyjson_mut_doc_set_root` (`retention-undecided`), `yyjson_mut_write_opts`.
- **`flb_json_prettify`** (`src/flb_json.c:1253-1416`): **`Unknown`**:
  - `call to uncontracted function \`flb_json_yyjson_init_alc\`` (at `:1266`)
  - plus alias-set widening (> 8 targets), `yyjson_read_opts`,
    `yyjson_write_opts`, `yyjson_doc_free`, `json_append_indent`, and loop
    re-acquisition diagnostics.

## Existing pinned tests checked

- `crates/qcore-c-gateway/tests/cg11_pointer_stores.rs:206`
  (`a_body_with_a_pointer_store_publishes_no_summary`): passes a **tracked**
  `q_alloc()` pointer `s` to `init(s)` and asserts `init` is refused.
- `crates/qcore-c-gateway/tests/member_store_retention.rs:181`
  (`a_body_whose_stores_are_all_rule_10v_publishes_no_summary`): passes a
  **formal** pointer `s` to `init(s)` and asserts `init` is refused.
