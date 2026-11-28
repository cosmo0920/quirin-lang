# W46-SDS-CAT-SAFE-IN-PLACE-REALLOC: prediction

Frozen before any tip measurement. Base `1e7b9a0f1` (integrate/r91).

**Disclosure.** The gateway amendment (`slot_move_co_actual.rs` and its two
hooks in `legacy_slot_move_borrow.rs`), the Lean module
`QCore.SlotMoveCoActual` and its fixtures were drafted in the worktree before
this file was committed. They were run only on the card's fixtures
(`crates/qcore-c-gateway/tests/slot_move_interior_borrow/in_place_realloc.rs`,
whose base verdicts the probe commit `1ef6aa346` pins). The base side of the
opt-in current run was in flight; nothing had been measured on a native
route.

## The follow-up's premise is stale

The brief asks for a resource v1 vocabulary item for reallocation through an
out slot, and for `cfl_sds_cat_safe` to be declared with it. Both landed with
card SLOT-MOVE-AND-INTERIOR-BORROW (main `ada8151c4`…`eb0a085ba`, 2026-10-08,
after CG24-ALIAS-EXTENT-FRAME-VOCABULARY's re-measure that the matrix entry
quotes): `resource_slot_moved(s, n)` (contract specification C04.15, gateway
rules 12x and 13a, `QCore.SlotMove`) states exactly the brief's meaning (the
slot keeps one obligation; on success the slot holds the possibly new object
under it; on failure the original stays owned; every other name of the old
object is invalidated and a later read refused as `slot-move-alias`, never
accused; a slot whose object the caller does not own alone is refused as
`slot-move-undecided`). `cfl_sds_cat_safe` and `cfl_sds_printf`
(quirin-provider-cfl `cfl/sds_lifetime.qv`) and ctraces' `sds_cat_safe`
are declared with it, pinned at `66910c10` and `046accf6`. That card moved
`format_metric_type`, `append_bytes_value`, `sds_cat_safe` and the four
`ctr_encode_text.c` formatters Unknown → Safe on the corpus (its report,
section 5), which is CTRACES-FORMATTER-CHAIN's discharge as well. Neither
matrix entry was retired. No other cfl function has a `cfl_sds_t *` slot
(`cfl_sds.h:68-79`: only `cfl_sds_cat_safe` and `cfl_sds_printf`).

The probe commit pins the brief's slot shapes on the synthetic `sm_cat` and
the production declaration. Every near miss the brief lists already refuses.
One shape does not: an actual of the moving call that names the slot's own
object (`sm_cat(&b, b)`, `sm_cat(&b, old)` with `old = b`) is `Safe` at base,
though the callee may read it after freeing it. That is the sound remainder
this card implements.

## Mechanism

Rule 12x amended: at a slot move whose slot holds one tracked identity (the
table's `Move`), every identifier the call's other actuals mention is read;
one whose binding targets the slot's identity refuses the call
(`slot-move-alias`, `Unknown`, the description naming the actual). The
decision composes after rule 12x's table and only ever turns a move into a
refusal.

## Census at base

`private/coactual_scan.py` (kept private) reads every `MOVER(&L, ...)` call
of the three declared slot movers in the prepared Fluent Bit tree
(`private/fb-046accf6`, 046accf6): 35 calls, **0** whose other actuals name
`L`. A caller slot passed through (`sm_cat(buf, t)`) is outside the
amendment: nothing moves in that body.

## Predicted moves

* opt-in current (`--monkey-linked`): no status move and no changed row.
* system, slice, corpus: none (the routes' slot-moving calls are a subset of
  the census's shape, and none hands the slot's object again).

```measure-prediction
route system
none
route slice
none
route corpus
none
```

**Pinned routes** (`quirin-audit measure --declared`) need inputs this host
does not have; the card records the refusal and measures the opt-in current
route base against tip.
