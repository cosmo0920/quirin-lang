# CFL-SDS-PRINTF-SLOT-MOVE-FORMS: prediction

Frozen before any tip measurement is read. Base `0da0e95c9`.

**Disclosure.** The vocabulary (loader, `SlotMove::result`), the gateway
hooks (`slot_move_forms.rs`, `legacy_slot_move_forms.rs` and the hook points
the report lists), the Lean module `QCore.SlotMoveForms`, the four
declarations and the tip fixtures were drafted before this file was
committed, and run only on the fixtures and unit tests. A tip side tree was
extracted and its full run (`scripts/run.sh tip`) started before this commit;
none of its output was read before the commit. The base readings below are
the only native readings taken.

## Probe at base

* Fixtures (`tests/slot_move_interior_borrow/slot_move_forms.rs`, probe
  commit): every trailing-argument call of `cfl_sds_printf` and
  `flb_sds_snprintf` is refused by the arity gate; under `cfl_sds_printf`'s
  `resource_return_none()` reading a bound result read after the slot's
  release, stored through a place, bound over a caller's slot, or handed to
  the next call as its format is `Safe`, and a handed-back (or directly
  returned) result is accused of the slot's leak (`Unsafe`, provisional);
  `flb_sds_printf` and `flb_sds_cat_utf8` are uncontracted.
* Call census over the prepared tree (`scripts/printf_rows.py`): the only
  analysed unit of either route that calls one of the four callees is
  `lib/ctraces/src/ctr_encode_text.c` (16 `cfl_sds_printf` calls, 6 with a
  trailing argument, all discarding the result). The fluent-bit-system
  route's eight files call none of them.
* One-unit base reading of `ctr_encode_text.c` (the opt-in route's command
  over a one-file selection, base release binary): every row holding a
  `cfl_sds_printf` call is `Unknown`, and its `cfl_sds_printf` leaves are
  rule 12x's slot refusals reached before classification: `buf` in the
  `format_*` helpers is a formal also handed to uncontracted helpers
  (`format_attributes`, `format_span`, ...), so it is not a caller's slot
  passed through ("neither `&NAME`, a caller's slot passed through, nor
  NULL"); `&buf` in `ctr_encode_text_create` holds a nullable or unresolved
  identity (`slot-move-undecided`). The arity gate is never reached, and each
  row also carries uncontracted-helper, indirect-access or identity leaves.

## Predicted moves

* Opt-in current: no status move and no changed row. The tail is read only
  after rule 12x's table admits the slot, which no row's call does.
* fluent-bit-system: no status move and no changed row (no call).
* Corpus and slice: the pinned routes cannot run on this host. Fluent Bit
  units with bound `flb_sds_printf` results (`flb_signv4.c`,
  `flb_config_map.c`, `flb_aws_msk_iam.c`, ...) are outside both measured
  routes; moves there are not predicted.

```measure-prediction
route system
none
```
