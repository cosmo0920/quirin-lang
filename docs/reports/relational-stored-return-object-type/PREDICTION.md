# RELATIONAL-STORED-RETURN-OBJECT-TYPE: prediction

Written and committed after the probe (`b1e59e9bc`) and before the semantic
commit. Base main `e55dddef3` (r114) plus RELATIONAL-INIT-DECLARATOR's tip
`4e3f92c61` (merge `611911b7b`).

## The change being predicted

Rule 11r(11): a test of `(NAME = f(…))` (written, from (2)'s stored-return
rewrite, or from (10)'s split declaration) is read as a test of `f`'s
returned value only when Clang types `NAME`, at the call's line, as an
object that holds every value of the call's return type unchanged: a signed
type of rank at least the return's for a signed return, the same unsigned
type for an unsigned one. Every other object, and a store whose types Clang
does not give at the call, refuses `relational-untested`. The probe showed
the base `Safe` on all 132 stored and written rows, including every narrower,
unsigned and `_Bool` object.

## Census (lexical, `scripts/census.py` over the 046accf6 source)

Sites of rule 11r(2)'s two assignment spellings whose callee has a declared
disposition (the 15 `resource_on_return` callees) or is a rule 11r(4)
literal-helper candidate (RELATIONAL-INIT-DECLARATOR's heuristic):

* **43** stored sites of declared callees (`cfl_array_append*`,
  `cfl_kvlist_insert*`, `cmt_mpack_consume_string_tag`,
  `ctr_mpack_consume_string_or_nil_tag`, `ctr_attributes_set_*`); every
  object is declared `int`;
* **1,682** literal-helper candidate sites (1,672 stored, 10 written) whose
  object is `int`, and **29** whose lexical type is something else. Of those
  29: `int64_t` ×7, `ssize_t`, `nghttp2_ssize` ×2 and WAMR's `int32` are
  signed and at least as wide as `int` (admitted when the helper returns
  `int`); the rest (`char *`, `const char *`, `WCHAR *`, `struct cfl_array
  *`, `double`) are a name collision with another unit's helper whose callee
  there returns no `int` (no disposition), and the three unresolved spellings
  are `int` on inspection (`mk_stop`, `popular_quantifier_num`,
  `get_and_pack_oci_fields_from_record`).

No site stores a disposition callee's result in a narrower, unsigned,
`_Bool` or enumeration object.

## Prediction

1. **No function status moves** on the opt-in current route or the
   fluent-bit-system route (block below), at the tip against both the base
   `e55dddef3` and the merged base `611911b7b`.
2. Should a row move against this prediction, it moves `Safe -> Unknown`
   only, its new leaf names the object and return types: either a narrow
   object the lexical census missed (a correct refusal of a false `Safe`,
   never an upstream defect) or a store whose Clang types the reader does not
   find at the call's line (a fail-closed refusal to be named). No row moves
   to `Safe`.
3. Diagnostics content is unchanged except at a refused site.

```measure-prediction
route current
none
route system
none
```
