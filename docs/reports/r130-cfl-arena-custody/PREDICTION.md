# R130-CFL-ARENA-EXT prediction

Written after the probe (`aa2bd2ea0`) and before the semantic commit, on base
`9e1ef771a`. This is a prediction, not a measurement.

The card adds one result mode, `resource_return_owned_unless(p, n)` (a new
contract spec subsection, C04.3.7): an owned result when the argument at `p`
is NULL, a block the argument's arena keeps otherwise. Its declarations live
in a table of their own, never in the function map, so every consumer that
does not read the table sees an uncontracted callee, exactly as today. Only
the gateway's direct-call route reads it, and only at a call of a declared
name. A row can therefore move only in a function that calls one of the
newly declared constructors.

The probe ([run/probe-call-sites.txt](run/probe-call-sites.txt)) found:

- none of the eight fluent-bit-system units calls a candidate (they are the
  units #43's `system_refs.sh` lists, and at `046accf6` no unit under `src/`
  or `plugins/` calls one at all);
- at `046accf6` the only callers are the CFL library's own units
  `lib/cfl/src/cfl_kvlist.c`, `cfl_array.c` and `cfl_variant.c`.

So no system row can move:

```measure-prediction
route system
none
```

On the base-versus-change `current` run over the three CFL units at
`046accf6` (this card's parity selection), a function row can move only if
it calls a declared constructor. Two of them pass a literal NULL arena
(`cfl_kvlist_create`, `cfl_array_create`), which resolves to the owned arm;
their rows may move from Unknown towards Safe if nothing else in the body is
refused. Every other caller passes a member `->arena` the gateway does not
decide, keeps both arms, and can move only from Unknown to Unknown (another
reason) or to Safe when every operation on the result is sound on both arms.
No row outside these three units, and no row that calls no candidate, may
move; any such movement is a stop. No move to Unsafe is expected: an
accusation that rests on an arena-conditional result is published as
Unknown unless its arm is decided.
