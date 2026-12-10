# R134-5: In-out reallocated buffer slot (rule 117) — prediction

Frozen before any implementation change. Base `7d7f585b2`.

## Mechanism (rule 117)

Rule 117 models a function body whose formal `p` (e.g. `flb_sds_t *buffer` or
`T **p`) is used solely as an in-out reallocated buffer slot:

- direct slot reallocation `*p = f(*p, ...)` where `f` has
  `ResourceReturnMode::Reallocated { parameter, nullable }` (with `*p` at
  `parameter`, and no co-actual alias of `p`/`*p`);
- temp-guarded slot reallocation `tmp = f(*p, ...)` with `*p = tmp` (and
  borrowed reads / null checks of `*p`);
- no escape, store of `p`, alias of `p`, release/consumption of `*p`, or other
  dereference of `p`.

The slot `*p` is lowered to a tracked slot local initialized with a live
non-null entry identity `s0` (representing the caller's owned object in `*p`).
Every normal return must leave `*p` holding exactly one live non-null tracked
identity (which is discharged as returned-via-slot to the caller); any other
live identity (including `s0` if `*p` was overwritten with `NULL` on a nullable
`Reallocated` failure path) is reported as `Leak` (`Unsafe`).

When a non-recursive body validates `Safe` under this lowering, W4 publishes a
derived `resource_slot_moved(p, nonnull)` summary (reusing rule 12x's
`RetainingContract` and caller-side transfer at `&local`). No new `.qv`
contract clause is added because `C04.15` (`resource_slot_moved`) already
expresses the caller-side custody contract.

## Predicted moves

- **`fluent-bit-core-throttle` (`src/flb_json.c`):**
  - `json_append_indent`: `Unknown` → `Unsafe` (provisional `Leak`:
    `*buffer = flb_sds_cat(*buffer, " ", 1); if (*buffer == NULL) return -1;`
    overwrites `*buffer` with `NULL` on `flb_sds_cat` failure while
    `flb_sds_cat`'s contract leaves the pre-call buffer owned). No summary
    published.
  - `json_append_escaped_string`: `Unknown` → `Unsafe` (provisional `Leak` on
    the same `*buffer = flb_sds_cat(*buffer, ...); if (*buffer == NULL) return -1;`
    pattern; `(const char *) &value[index]` at `:224` may also retain an
    indirect-access diagnostic, while `Unsafe` dominates in `Safe < Pending < Unknown < Unsafe`).
    No summary published.
  - `render_msgpack_*`, `render_mutable_*`, `flb_json_prettify`: stay `Unknown`
    (out of scope: recursive renderers, uncontracted callees, alias-set cap).
  - Reduced safe fixtures (`tmp = flb_sds_cat(*buf, ...); if (!tmp) return -1; *buf = tmp;`
    and non-nullable `*buf = xrealloc(*buf, ...);`): helper and caller passing
    `&local` both move `Unknown` → `Safe`.
- **`system`, `slice`, `corpus`:** `none`.

```measure-prediction
route system
none
route slice
none
route corpus
none
```
