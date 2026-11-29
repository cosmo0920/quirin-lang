# SLOT-MOVE-SUMMARY-INFERENCE: prediction

Frozen before any tip measurement. Base `1c948fa14`.

**Disclosure.** The gateway amendment (`slot_move_summary.rs`,
`legacy_slot_move_summary.rs` and their hooks in `legacy_summary.rs`,
`legacy_slot_move_borrow.rs`, `legacy_c.rs` and `lib.rs`), the Lean module
`QCore.SlotMoveSummary`, the rule 12x and C04.15 text and the flipped fixture
pins were drafted in the worktree before this file was committed. They were
run only on the card's fixtures
(`crates/qcore-c-gateway/tests/slot_move_interior_borrow/slot_move_summary.rs`,
whose base verdicts the probe commit `b5f18cd87` pins). The **base** side of
the opt-in current run (`1c948fa14`, 046accf6, `--monkey-linked`) had
finished and was read for the census below; nothing has been measured at the
tip.

## Census at base

Base opt-in current: 1,223 Safe / 2 Pending / 3,572 Unknown / 7 Unsafe.
The slot-mover leaves are r95's exactly: 156 "neither `&NAME`, a caller's
slot passed through, nor NULL" (106 `cfl_sds_cat_safe` on 15 functions, 42
`sds_cat_safe` on 4, 8 `cfl_sds_printf` on 4) plus 9 `slot-move-undecided`,
on 31 Unknown rows, all in `cmt_encode_{influx,prometheus,splunk_hec,text}.c`
and `ctr_encode_text.c` (`scripts/slot_rows.py`).

Every one of the 31 rows carries other leaves (indirect member access,
unresolved identities, uncontracted callees). The lexical pass-through
census (`scripts/census.py`, `artifacts/census-*.tsv`) finds 19 functions
that become passed-through once in-unit helpers are read as slot movers, but
a helper publishes a summary only when its own body validates, and the
helpers those 19 forward to are themselves `Unknown` at base
(`metric_escape`, `format_metric_name`, `format_context_common`,
`append_histogram_metric_value` in `cmt_encode_text.c`,
`append_exp_histogram_metric_value`, `append_string`, `format_span`, …), or
lie in a recursive component (`append_variant_value` ↔ `append_array_value`
↔ `append_kvlist_value`; `format_array` ↔ `format_attributes`). The helpers
that do validate are the ones already `Safe` at base: influx's
`append_histogram_metric_value` and `append_summary_metric_value`, text's
`append_bytes_value` and `append_summary_metric_value`, splunk's
`format_metric_type`, and ctraces' `format_string`, `format_int64`,
`format_uint64`, `format_double`, `format_bool`. Their callers are `Unknown`
for other reasons, so no caller becomes clean.

The four unsound `Safe`s the probe pinned have no instance here: every caller
of those `Safe` helpers is already `Unknown`.

## Predicted moves

* **opt-in current (`--monkey-linked`): no status move.** Totals unchanged.
  Leaves change only on `Unknown` rows that call one of the ten helpers above
  without passing their own slot through: their call, previously a borrowed
  call, is now a slot move whose slot is a caller formal that is not passed
  through, so each such call gains a "neither `&NAME`…" leaf (or, should
  the helper fail to validate at the tip, a "call to uncontracted function"
  leaf). Expected rows: influx `append_metric_value`; text
  `append_variant_value` and `append_metric_value`; splunk
  `format_histogram_bucket` and `format_summary_metric`; ctraces
  `format_array` and `format_attributes`. No other row changes.
* **system:** none. None of the eight `fluent-bit-system` files calls a
  declared slot mover (`cfl_sds_cat_safe`, `cfl_sds_printf`, `sds_cat_safe`
  are the only `resource_slot_moved` declarations), so no body there has a
  passed-through formal and every route is the older one. Not run.
* **slice, corpus:** none, by the same reading: the corpus's slot-moving
  helpers are these encoders, whose `Safe` helpers have only non-`Safe`
  callers.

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
