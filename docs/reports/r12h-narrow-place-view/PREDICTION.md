# R12H-NARROW: prediction

Committed before any implementation commit. Base `7990ad584` (main with FQ
batch 3). USER DECISION 2026-12-14: "Yes, make a card to narrow rule 12h (3)".

**What was known when this was written.** Hook H-U
(`legacy_cast_semantics.rs::uncast_value_statement`) asks
`place_view_at_actual` (rule 12h (3), round 3 of
CG10-INDIRECT-ACCESS-SOLE-RESIDUALS) whether to remove a cast of a
member-chain place at a call actual. That table removes every
identity-preserving class (`byte-view`, `typed-view`, `punned-view`,
`qualifier`) with no `volatile`/`_Atomic` result, whatever the pointee. Rule
10k's FL-05 amendment (`typed_actual_cast_sizeof::admit_pointer_cast_actual`)
admits only `byte-view`, `typed-view` and `qualifier`, with no `volatile` or
`_Atomic` pointee on either side, and only a positively classified pointee
(`void`/character, builtin scalar, tagged `struct`). Through `struct t *t`,
`d_len((mtx_t *)t->data)` (a typedef'd union pointee) and
`d_len((int *)t->next)` (a `punned-view`) are `Safe` at the base; through
`t_t *t` both are `Unknown` (FQ-3 integration fix `901401725`).

## Planned change

`place_view_at_actual` decides with FL-05's classifier (one shared function in
`typed_actual_cast_sizeof.rs`), at a call actual of a member-chain place. Every
cast the narrowed table keeps is left in the statement, which keeps the older
routes' refusal. `QCore.CastActualPlace` gets the narrowed decision, its
vectors and theorems (a punned view and an unclassified pointee are never
removed; the narrowed table refines round 3's). Only admissions are removed.

## Predicted movements (opt-in `current --monkey-linked`, Fluent Bit `046accf6`)

* **No Unknown -> Safe move, no new Unsafe**, by construction: H-U is asked
  last and only for a refused statement; removing fewer casts can only leave
  more statements refused.
* **Safe -> Unknown**: zero or a few rows. A row moves only when its sole
  admission of a refused statement came from H-U removing a `punned-view`, a
  cast to a pointer to a `union`, an untagged or typedef-only record, a
  pointer or a function, or a cast dropping `volatile`/`_Atomic`, of a member
  place at a call actual. The likely shapes are `(T **)p->f` and
  `(foo_t *)p->f` over an anonymous-record typedef (precision costs, the
  callee reading bytes through `const void *`) and punned record views. The
  count is not predicted.
* **Re-attributions**: Unknown rows whose leaf set gains the gate's refusal
  at such a statement (the leaf the uncast statement used to hide).

```measure-prediction
route opt-in-current
move * Safe -> Unknown
```

The block is descriptive: the route is the opt-in `current` run, not a
`quirin-audit measure` route, so it is not checked by `--declared`.
