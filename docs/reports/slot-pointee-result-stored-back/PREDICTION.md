# SLOT-POINTEE-RESULT-STORED-BACK: prediction

Committed after the probe and before the semantic commit. Base `49f268f62`
(main, r104) with CFL-SDS-PRINTF-SLOT-MOVE-FORMS (`7b157d4c5`, r108) merged.

## What the change does

`L = R`, where every borrow record `R` holds is a live slot pointee result of
`L` itself, `R` is proven non-null on the arm, and `L` holds exactly the one
live identity `R` targets, is transferred as a no-op: `L` keeps its identity
and obligation, `R`'s borrow ends. Every other store keeps r108's reading.

## Census (lexical, `scripts/census.py`, Fluent Bit 046accf6)

90 tree calls of the shape `R = f(&L, ...); if (!R) ...; L = R;`
(`flb_sds_printf` 88, `cfl_sds_printf` 2), none untested; one in
`tests/internal/sds.c`. On the measured routes only one lies in an analysed
unit: `src/flb_task.c::flb_task_running_print` (fluent-bit-system, both
units). Its row is `Unknown` at base for leaves this card does not touch
(`mk_list_size` uncontracted, an indirect member access, the loop's
`routes`/`tmp` identities). The opt-in current route analyses no unit with a
stored-back call (r108's census: its only slot-pointee callee unit is
`lib/ctraces/src/ctr_encode_text.c`, results discarded).

```measure-prediction
route system
none
route corpus
none
```

`system` is the fluent-bit-system route: no status move; at most one
leaf-only change (`flb_task_running_print`). The pinned corpus route cannot
run on this host; the opt-in current route (`current --monkey-linked`, not a
`--declared` route) is predicted the same way: no status move, no changed
row.

Moves between `49f268f62` and the tip that are r108's own (its declarations
of `flb_sds_printf` and `flb_sds_cat_utf8`) are attributed by a second,
pre-change run of the merge commit.
