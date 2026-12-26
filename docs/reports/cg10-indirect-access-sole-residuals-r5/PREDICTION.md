# Prediction: CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 5, rule 78a

Committed before the implementation commit. Base `68ec4a45e`. The ranking it
rests on is read from the saved audit `private/two-cards-audit/after` (Fluent
Bit 1a9b0d53, older than the base); the base's own unit-scoped run was still
queued when this was written. The implementation existed uncommitted in the
working tree and had been probed on synthetic functions only, on no Fluent Bit
unit.

Rule 78a reads `P - Q`, `P == Q`, `P < Q` and `!P` over object pointers as a
scalar at the statement route and at a call actual.

* **Unknown -> Safe:** `LZ4HC_init_internal` (`lz4hc.c:102`) and
  `cio_file_resize` (`cio_file.c:1593`), each a single-leaf row. Possibly one or
  two callers through a new summary. No other row.
* **Access leaves:** 51 leaves on a statement hold a pointer pair and nothing
  else the reader refuses; 25 to 45 of them go. The rest name a pointer
  variable some path binds, which the rule refuses.
* **Safe -> anything else:** none. **New Unsafe:** none. **Pending:** none.
