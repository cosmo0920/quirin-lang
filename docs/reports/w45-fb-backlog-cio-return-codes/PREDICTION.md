# W45-FB-BACKLOG-CIO-RETURN-CODES prediction

Committed after the probe and before the semantic commit. Base `1c948fa14`.
Fluent Bit 046accf6 (`private/fb-046accf6`); `lib/chunkio` is byte-identical
at 66910c10.

**What changes.** Two qcore-provider-chunkio declarations, each read from its
body: `cio_error_get` (`chunkio/chunk_residency.qv`) and
`cio_chunk_get_real_size` (`chunkio/chunk_sizes.qv`), both
`resource_borrowed(ch)` + `resource_return_none()`. `cio_chunk_lock` stays
undeclared (its body reaches `cio_log_print`'s configurable callback through
`cio_file_sync`, the reach W46-FLUENT-*-CALLBACK-EFFECT refuses a neutral
contract for). `cio_chunk_up_force` keeps its existing plain declaration:
every one of its return codes leaves the chunk borrowed, so a C04.13
disposition would be degenerate and is rejected (invariant 5). No gateway
rule, vocabulary, schema or route changes.

**What it reaches at base (system route, 124 / 0 / 320 / 4).**

* `sb.c::sb_segregate_chunks` (Unknown, 20 leaves): `call to uncontracted
  function `cio_error_get`` (:415). The `cio_chunk_lock` leaf (:480) stays.
* `sb.c::sb_append_chunk_to_segregated_backlogs` (Unknown, 8 leaves):
  `call to uncontracted function `cio_chunk_get_real_size`` (:317).
* `flb_input_chunk.c::flb_input_chunk_get_real_size` (Unknown, 2 leaves,
  static and shared variants): the `cio_chunk_get_real_size` leaf (:772);
  the `cio_meta_size` leaf stays.

**Predicted leaves.** Those four uncontracted-call leaves leave their rows; a
trade for another refusal at the same line is possible (none expected: every
actual is a plain local). No other leaf moves.

**Predicted statuses: no move.** Every reached row keeps other leaves, so the
system totals stay 124 / 0 / 320 / 4. OB-9 stays Unknown:
`sb_segregate_chunks` keeps 19 leaves, and no clause states its relation.

```measure-prediction
route system
none
```

**Opt-in current (added after the base opt-in run finished, before the tip's
had).** Base 1,223 / 2 / 3,572 / 7. `sb.c` is not in that selection. The
reached rows are `flb_input_chunk.c::flb_input_chunk_get_real_size` (static
and shared, 2 leaves each): its `cio_chunk_get_real_size` leaf (:772)
clears, and `cio_meta_size` stays. In the ChunkIO home units, `cio_error_get`'s
own row is Safe at base (`return ch->error_n;`), so its summary agrees with
the declaration and nothing is withdrawn. `cio_chunk_get_real_size`'s own
row is Unknown at base (uncontracted `cio_error_reset`, unresolved `ch`), so
it publishes no summary and the declaration stands as a declared assumption.
No status move predicted; totals unchanged.
