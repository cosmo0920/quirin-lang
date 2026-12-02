# RELATIONAL-INIT-DECLARATOR: prediction

Written and committed after the probe (`8fbc29984`) and before the semantic
commit. Base `af33ab17f` (r108) plus the ATS2 review records `b19d4e728`.

## The change being predicted

Rule 11r(10): `T NAME = f(ARGS);` followed immediately by an `if` that rule
11r(2)'s stored-return rewrite reads is split into `T NAME; NAME = f(ARGS);`
first, so it ends as the assignment form's rewrite. Admitted only for a
single plain declarator of `int`, `long` or `signed` (optionally `const`)
with the call as the whole initializer, and only where the rewrite then
fires. Every other site is unchanged.

## Census (lexical, `scripts/census.py` over the 046accf6 source)

2,089 initialized declarations `SPECIFIERS NAME = CALLEE(...);` are tested by
the next `if` in the prepared Fluent Bit tree (every callee). Of these:

* **0** call one of the 15 callees with a declared disposition
  (`resource_on_return` in `providers/*/contracts`);
* **22** call a function the tree defines as an `int` helper whose every
  `return` is a literal (the candidates for a rule 11r(4) body-derived
  disposition); 21 of them spell an admitted type. A body-derived
  disposition exists only where the classes' custody contracts disagree
  (the summary route publishes none otherwise), which none of these
  helpers' names suggests (they return status codes without handing
  resources on: `check_filenames`, `nextrune`, `parse_args`,
  `get_msgpack_obj`, `azure_*_store_init`, …), and most sit in units the
  opt-in current route or the system selection does not analyse (tests,
  fuzzers, sqlite, zstd tests).

## Prediction

1. **No function status moves** on the opt-in current route or the
   fluent-bit-system route (block below). The split fires only where a
   disposition exists, and the census finds no declared disposition at an
   initialized declaration and no helper likely to carry a body-derived one.
2. Should a row move against this prediction, it moves to exactly the
   status its assignment-form spelling reads; an `Unknown -> Safe` is
   justified only by showing that spelling Safe. No `Safe -> non-Safe`.
3. Diagnostics content is unchanged except at a split site.

```measure-prediction
route current
none
route system
none
```
