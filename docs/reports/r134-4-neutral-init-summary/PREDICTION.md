# R134-4 prediction

Written after the base probe (`85c4a884a`), before the implementation commit.
Base `7d7f585b2`. A prediction, not a measurement.

## Summary of planned change (gateway rule 116)

Relax the W4 summary gate (`legacy_summary.rs`, rule 10v's `has_pointer_store`)
for neutral struct initialisers whose every admitted pointer store writes a
neutral value (`Null`, `StringLiteral`, or `Function`) into a member of an
unrebound formal (or a local record of the body's own frame), releasing
nothing, retaining nothing, and returning no custody.

Publish the summary as a retaining declaration with empty `retentions` /
`path_retentions` and non-empty `overwritten_paths` (withheld from the ordinary
function map, so any consumer that ignores overwrites sees an uncontracted
callee). At call sites (`legacy_retained_by.rs`), admit a neutral-overwrite
summary **only** when the actual at each overwritten formal position is `&local`
for a single automatic, non-pointer, non-array, non-volatile local aggregate
object of the caller whose name is never tracked, never carries a target or
unknown binding on any place rooted at it, and holds no active retention.
Any other actual — including a tracked owner (`q_alloc()`), a formal pointer,
a global, or a local with a tracked/unknown member binding — stays refused.

## Predicted `src/flb_json.c` movement

- `flb_json_yyjson_init_alc` (`:133-139`): stays `Safe`, now publishes a
  neutral-init summary with overwritten paths `allocator.malloc`,
  `allocator.realloc`, `allocator.free`, `allocator.ctx`.
- `flb_json_tree_read` (`:1883-1897`), `render_msgpack_document_yyjson`
  (`:653-687`), `render_mutable_document_yyjson` (`:689-725`), and
  `flb_json_prettify` (`:1253-1416`): all four stop reporting
  `call to uncontracted function \`flb_json_yyjson_init_alc\`` at their
  `flb_json_yyjson_init_alc(&allocator)` call sites (`:1891`, `:663`, `:703`,
  `:1266`).
- All four remain `Unknown` in `src/flb_json.c` because of independent
  remaining blockers (`yyjson_read_opts` / `yyjson_mut_doc_new` /
  `yyjson_mut_write_opts` requiring literal `0` for `alc`, uncontracted
  `msgpack_to_yyjson_mut` / `mutable_to_yyjson_mut` / `json_append_indent`,
  `yyjson_mut_doc_set_root` `retention-undecided`, and `flb_json_prettify`
  alias-set widening).
- Reduced fixtures modelling `flb_json_yyjson_init_alc(&allocator)` without
  the custom-allocator `yyjson_*` restriction move `Unknown -> Safe`.

```measure-prediction
route system
none
```
