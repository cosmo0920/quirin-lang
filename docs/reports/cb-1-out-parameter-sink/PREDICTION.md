# CB-1 prediction: out-parameter as ownership sink

Card CB-1 (USER DIRECTION 2026-12-14: "We have some custody breakage paths so
we need to fix them"), evaluation row 1: `cm_utils_variant_convert`
(`plugins/processor_content_modifier/cm_utils.c`, Fluent Bit 26af7778b95,
lines 159-447; the evaluation's HEAD 11b1abf9c lines 445 <- 355). Base
1e576b48c. Written before the implementation was committed.

## Reproduction

The route that audits the unit is `fluent-bit-plugin`
(`contract/profiles/fluent-bit/plugin-selection.json`, `prepare --run
--fb-plugin`); no committed report holds its rows for 26af7778. Two
reproductions:

1. **Gateway, verbatim body** (scratch probe, not committed): the
   preprocessed definition of `cm_utils_variant_convert` at 26af7778
   (`clang -E -P` with the unit's compile command), analysed by
   `analyze_unrestricted_c11` with the provider contracts it calls restated
   (the cfl constructors `resource_return_owned(nullable)`,
   `cfl_variant_destroy` `resource_released(instance, nullable)`, libc's
   `strtod`-family `resource_out_derived`, and the function's own declared
   disposition from `processor_content_modifier.qv`). Row: **`Unsafe`**, with
   leaves `alias set exceeded 8 targets and was widened` (line 0), `indirect
   memory access is outside the resource projection` (the `errno` read),
   `UnknownAlias input_value/tmp`, `store through `*output_value` without an
   out-parameter contract` at the store, and four `Leak` leaves at `return
   FLB_TRUE;`, the next line, whose acquisitions are `cfl_variant_create_*`
   calls (the evaluation's leaf: leak at the return, acquisition at the
   `cfl_variant_create_from_uint64` arm).
2. **The route itself**: `quirin-audit current --selection` over
   `cm_utils.c`, `cm_logs.c`, `cm_metrics.c`, `cm_traces.c`, `labels.c` and
   `otel_envelope.c` (the plugin route's arguments, a 26af7778 `git archive`
   configured as `prepare` configures it), base and tip binaries, through
   `gate_slot.py audit`. Recorded in the report when the audit queue admits
   it.

## Attribution

The leak leaf is produced by the exit's leak report after a refused store,
not by any out-slot rule:

* `*output_value = tmp;` is an `Alias` into the indirect place
  `*output_value`. The function's own declared disposition (`ne 0` ->
  `resource_out(output_value, nullable)`, `eq 0` -> borrowed) is read by rule
  12s(2)'s class row (`relational_forwarding::relational_row`), which needs
  every class's restricted body to validate with no diagnostic. This body has
  other refusals and a widened binding, so no class validates and the row
  falls back to the contract-free analysis, where the slot is unsanctioned
  and the store is refused (`reject_unsanctioned_store`).
* The refusal poisons pointer bindings but changes no resource status. The
  identity the store hands on is withdrawn by rule 5l's refused hand-on
  (W44-LEAK-PIN-AUDIT, `refused_operands::handed_sites`), which reads the
  stored binding's **targets**. `tmp` is assigned a fresh variant on about
  twenty branches; the state join (`AbstractState::join`) widens a binding
  past `MAX_ALIAS_TARGETS` = 8 sites to `unknown` and **clears its
  targets**. So the refused store withdrew nothing, and the exit accused
  every live site `tmp` may have been.
* Measured on a synthetic converter (`n` arms each `t = x_alloc(k)`, then
  `*o = t; return 1;`): with 2 and 8 arms the undeclared converter is
  `Unknown` (the refusal only) and the declared one `Safe` (the class row
  validates); with 9 and 10 arms both are `Unsafe` with a `leak`. The
  out-parameter model is not what misses the transfer: the widening hides
  the stored identity from the refused hand-on.

Why the transfer cannot be modelled soundly here (preference 1): the class
row needs the whole restricted body `Safe`, and this body keeps the widening,
the `errno` indirect read and an `UnknownAlias` regardless of the slot. So the
card takes preference 2: the leak leaf is withheld behind the named refusal
the row already carries, and the row becomes `Unknown`.

## Existing follow-ups

None covers the mechanism. OUT-PARAMETER-NULLABLE-SITE,
OUT-PARAMETER-BORROWED-SLOT, OUT-SLOT-* and
CG19-ATOMIC-FORMAL-VALUE-STORE-OUT-PARAMETER are about summaries a slot store
could publish; UNKNOWN-ALIAS-REFUSAL-HAND-ON-CENSUS is about `UnknownAlias`
refusals, not an `Unsupported` store whose binding was widened. Register
CUSTODY-BREAKAGE-OUT-PARAMETER-SINK (this card; retired by it) and
CUSTODY-BREAKAGE-WIDENED-NULL-GUARD (HEAD's `if (!tmp) return CFL_FALSE;`
guard reads over the widened binding and accuses the null edge, measured on
the verbatim body with the guard inserted).

## Prediction

* `cm_utils_variant_convert`: `Unsafe` (leaks at `return FLB_TRUE;`) ->
  `Unknown`, leaves: the store refusal, the widening, the `errno` read and
  the `UnknownAlias`; no leak.
* Callers (`cm_utils_hash_transformer`, `cm_logs.c`, `cm_metrics.c`,
  `cm_traces.c`): unchanged. They read the declared disposition, not the
  body; their `!= FLB_TRUE` tests reach disagreeing classes and stay
  `relational-untested`.
* True-positive controls unchanged: `metrics_add_kvlist`
  (`otel_envelope.c`) and `process_label_modification_kvlist_setting`
  (`labels.c`) keep their leak leaves; neither stores through a slot.
* Elsewhere: only withdrawals, never a `Safe` move. A row moves only if a
  leak it reports rests on a widened (more than eight sites) binding stored
  through an unsanctioned out slot; such a row goes `Unsafe` -> `Unknown` or
  loses those leak leaves. Existing gateway suites and pins: no move.

```measure-prediction
route cb1-narrow
move cm_utils_variant_convert Unsafe -> Unknown
```
