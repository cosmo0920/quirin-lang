# CB-5 prediction: errno as both an assignment guard and a later error test

Written from the base `31a4bc13c` fixture probe and the source reading below,
before the production runs (`run/`) were read. The implementation was drafted
in the same session; the prediction is what it was built to do.

## Site

Evaluation row 7 (`new_integer`, `plugins/processor_fts/fts_values.c`; HEAD
`11b1abf9c` 1413 <- 1405). At the analysed snapshot `26af7778b95` the lines are
the same: 1413 <- 1405 (unsigned arm) and 1413 <- 1409 (signed arm):

```c
1402        errno = 0;
1403        if (is_unsigned) {
1404            unsigned_value = strtoull(str, &end, 10);
1405            v = errno == ERANGE ? NULL : cfl_variant_create_from_uint64(unsigned_value);
...
1409            v = errno == ERANGE ? NULL : cfl_variant_create_from_int64(signed_value);
1410        }
1411
1412        if (errno == ERANGE) {
1413            return luaL_error(l, "integer outside 64-bit range");
```

## Attribution

- The two `errno == ERANGE` comparisons are rule 5h's scalar accessor
  observations (W48-BOTTOM-UP-BATCH3, `legacy_condition_desugar.rs`
  `scalar_accessor_condition`): `(*__errno_location ()) == 34` lowers to the
  `__errno_location` `ContractCall` and a `NoOp` decision that keeps both
  successors and refines neither. The ternary is lowered through the same
  condition plan (true arm `Clear v`, false arm the owned constructor call).
- Each observation is therefore explored independently. The path
  `!= 34` (acquire `v`) -> `== 34` (return) keeps `v` live at the exit, and
  `report_leaks` publishes `Leak { acquisition_line }` there: `Unsafe`.
- Why it misses the correlation: the route states no value, by design (rule
  5h: "No pointer identity, scalar value ... follows"); `libc/errno.qv`
  declares the accessor's custody only and "nothing about which library
  functions set it".
- The opposite direction (errno treated as an ordinary variable no call
  writes) does not occur: no observation removes a successor, so no real leak
  can disappear through a wrong correlation.

## Verdict this deserves

The leak path is feasible only if a call between the two reads stores
`ERANGE` into `errno`. C11 7.5p3 permits a library call to set `errno`
nonzero whether or not there is an error unless its description says
otherwise, so the path is not infeasible; no contract states that
`cfl_variant_create_from_uint64` (-> `malloc`) stores `ERANGE`, so it is not
a validated reachable violation either. Neither `Safe` nor `Unsafe`: a named
refusal, `Unknown`.

## Predicted movement

- `new_integer`: its `leak` leaves (1405/1409 acquisitions, exit 1413) become
  the rule 5h refusal; the row moves `Unsafe` -> `Unknown` (or stays
  `Unknown` if other refusals already hold it there; a leak dominates the
  join, so it was `Unsafe`).
- `metrics_add_kvlist` (`otel_envelope.c`) and
  `process_label_modification_kvlist_setting` (`labels.c`): no scalar
  observation guards their leaks; unchanged, leak kept.
- No other row in the three units moves, except any other leak resting on two
  disagreeing scalar observations of the same object and literal.
- Fixtures: the three `new_integer` shapes move `Unsafe` -> `Unknown`; the
  explicit-store, unguarded, different-literal and unguarded-exit controls
  keep their leak; a correct body stays `Safe`.
