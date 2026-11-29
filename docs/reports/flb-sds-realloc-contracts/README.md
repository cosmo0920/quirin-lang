# FLB-SDS-REALLOC-CONTRACTS

USER DECISION 2026-11-29: "we must write down sds realloc contracts for SDS".
Base `1c948fa14`. Fluent Bit 046accf6 (prepared tree `private/fb-046accf6`).
The prediction is [PREDICTION.md](PREDICTION.md), committed before the
semantic commit.

## 1. The bodies

`src/flb_sds.c` and `include/fluent-bit/flb_sds.h` are byte-identical at
046accf6 and 66910c10 (SHA-256 `83bc0ffc6c686c3a…` and `275ed9d6f8bf1afd…`).
66910c10 has no checkout on this host; the two files were fetched from the
public upstream repository at that commit and compared byte for byte. Each
reading below is written above its declaration in
`providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv`.

| Function | Reading | Declared |
|---|---|---|
| `flb_sds_increase` (`:98-118`) | one `flb_realloc` of the header; NULL leaves `s`, success consumes it | `resource_owned(s, nonnull)` + `resource_return_reallocated(s, nullable)` |
| `flb_sds_cat` (`:120-141`), `flb_sds_copy` (`:260-281`) | at most one growth, before any write; its NULL is returned at once | same; `str` borrowed (copied) |
| `flb_sds_cat_esc` (`:216-257`) | a growth inside the loop may fail after an earlier one consumed `s`: NULL with `s` gone and the buffer leaked | **not declared** |
| `flb_sds_cat_safe` (`:204-214`) | the slot keeps the original on failure, the grown string on success | `resource_slot_moved(buf, nonnull)`, `int` result `resource_return_none()` |
| `flb_sds_snprintf` (`:397-420`, variadic) | every return leaves the slot one owned string | `resource_slot_moved(str, nonnull)`, no tail, `int` result none |
| `flb_sds_printf` (`:328-379`), `flb_sds_cat_utf8` (`:283-326`) | slot moves whose pointer result is `*sds` or NULL | **not declared** (section 3) |
| `flb_sds_create`, `flb_sds_create_size` | fresh string or NULL | `resource_return_owned(nullable)` |
| `flb_sds_trim` and the seven header `static inline` helpers | read or set the header in place | every position borrowed, result none |

`nonnull` everywhere a body reads `s - 16` without testing `s`: unlike
cfl's functions, none of Fluent Bit's growing functions tests its string, so
a caller whose string may be NULL is refused (cfl's `nullable` would admit
it). The `int` results of the two slot movers need no return-code split: the
slot owes one string on both classes (`SLOT-MOVE-RETURN-CODE-SPLIT` is about
a slot whose effect differs by class). In `src/flb_sds.c` itself both slot
movers store through the slot, so rule 13a withdraws their declarations
there, as for `cfl_sds_cat_safe`; no route analyses that unit.

## 2. Gateway rule 109: a reallocation handed its own object again

The fixtures found `flb_sds_cat(s, s, n)`, `flb_sds_cat(s, (const char *) s,
n)` and `old = s; flb_sds_cat(s, old, n)` **Safe** at base over the new
declaration, though `flb_sds_cat` reads `str` after growing `s` (`:128-134`).
`resource_return_reallocated` does not say in which order the callee reads
and frees, so [rule 109](../../agents/gateway.md#constraint-109) refuses a
reallocating call whose other actual mentions, at any depth, a name bound to
the reallocated object's identity (`reallocation-co-actual`, `Unknown`, never
accused), as rule 12x's amendment does for slot moves. A parenthesised
`sizeof` operand (not evaluated) and a member name after `->`/`.` (its base
is read instead) are excluded. It only adds refusals. Code:
`crates/qcore-c-gateway/src/realloc_co_actual.rs` (pure),
`legacy_realloc_co_actual.rs` (route G). Lean `QCore.ReallocCoActual`, nine
theorems, standard axioms only. Contract spec C04.3 gains the requirement.

## 3. Why `flb_sds_printf` and `flb_sds_cat_utf8` stay undeclared

cfl reads `cfl_sds_printf`'s pointer result as `resource_return_none()`,
exact because every covered call discards it. Under that reading the
fixture `a_slot_result_read_as_none_is_not_exact_for_a_bound_result` shows a
bound result read after the slot's release is **Safe**, and one handed back
is accused of the slot's leak. Here covered calls bind the result: five
two-actual `flb_sds_printf` calls on locals (`flb_config_map.c:232`,
`flb_signv4.c:893`, `flb_signv4_ng.c:828`, `flb_aws_msk_iam.c:311`, `:491`)
and both `flb_sds_cat_utf8` calls. Declaring them would admit that shape, so
they are left to `CFL-SDS-PRINTF-SLOT-MOVE-FORMS` (amended). The same entry
now records that `cfl_sds_printf`'s declaration is sound only while no
covered call binds its result: a property of today's calls, not a mechanism.

## 4. Fixtures

`crates/qcore-c-gateway/tests/slot_move_interior_borrow/flb_sds_contracts.rs`
(a module of the existing target, no new binary), over the production module:
the `tmp` idiom of each reallocator Safe; an old name read after the
reallocation refused; a failure arm that forgets the kept string accused of
the leak, as is `s = flb_sds_cat(s, …)` (provisional findings over a
declaration, never upstream claims); possibly-NULL strings refused; the rule
109 co-actual shapes refused and the rebound alias and `sizeof` operand
admitted; `flb_sds_cat_safe` tested or discarded Safe, possibly-NULL slot,
r95 co-actual and old alias refused; `flb_sds_snprintf` with a trailing
argument refused by the arity gate; the header helpers beside their own
bodies Safe; the undeclared ones refused. Nine tests, plus seven unit tests
in `realloc_co_actual.rs`.

## 5. Measurement

Opt-in `current --monkey-linked` and the fluent-bit-system route, base
`1c948fa14` against tip, each from its own `git archive` tree and release
binary (`scripts/run.sh`, `opt-in-current.sh`, `system.sh`; digests in
`artifacts/digests.sha256`). Pinned routes (`quirin-audit measure
--declared`) cannot run on this host (no `build/cycle19` inputs): not run,
nothing fabricated.

The first tip (`d2d9934fa`) selected none of the new declarations: both
routes select modules through `cycle19-resource-contracts.json`, which the
next commit (`fb5e7267f`) amends, as FB-RETRY-LIFECYCLE-CONTRACTS had to. That
run is rule 109 alone, and equals the base row for row on both routes.

| Route | Base | Tip `fb5e7267f` |
|---|---|---|
| opt-in current | 1,223 / 2 / 3,572 / 7 | 1,223 / 2 / 3,572 / 7, no changed row |
| system | 124 / 0 / 320 / 4 | **126** / 0 / **318** / 4 |

Safe / Pending / Unknown / Unsafe. The opt-in route has no uncontracted
`flb_sds` leaf at base (its units are librdkafka, cmetrics, Monkey, ctraces,
chunkio and `flb_input_chunk.c`). On the system route:

* **Unknown → Safe, `flb_output_net_default`, both `src/flb_output.c` units
  (static and shared).** Base leaf: `indirect memory access` at the store
  `ins->host.name = flb_sds_create(host);` (`flb_output.c:1298`). With
  `flb_sds_create` declared owned-nullable the store is a hand-off of the
  fresh string into a member of the caller's `ins`, made only where
  `ins->host.name` was NULL, so no object is lost and nothing is left owed
  here. The row rests on the `flb_sds_create` declaration alone
  (`contract_dependencies`), read from its body: `strlen` then
  `flb_sds_create_len`, a fresh allocation or NULL. **Unpredicted**: the
  prediction said no status move on this route.
* `flb_output_set_property` (both units) loses its `flb_sds_create` leaf and
  one unresolved-identity leaf; `flb_task_running_print` (both units) loses
  its `flb_sds_create_size` and `flb_sds_len_set` leaves. Both stay Unknown
  on their other refusals, as predicted.

No Safe → non-Safe move, no new Unsafe, no rule 109 refusal on either route
(the lexical census in `artifacts/co-actual-census.json` finds no co-actual
call in an analysed unit).

## 6. Pins and locks

`providers/contracts.py sync` regenerated the inventory lock and the load
path (one new module, fifteen declarations). `quirin-audit pin` at 046accf6
recorded the fifteen (`scripts/pin.sh`; 106 recorded, the 3 pre-existing
not-in-force entries unchanged; `--check` exits 1 naming those three
pre-existing entries only, none of this card's); `pin --verify-contracts` and `providers/contracts.py check` exit 0.
No identity is recorded at 66910c10. The crate's `src/lib.rs` contract index
lists the module (`c1beb0d17`, after the provider gate's
`index_is_exactly_the_contract_tree` caught its absence).

## 7. Follow-ups

* `FLB-SDS-CAT-ESC-CONSUMED-FAILURE` (new): `flb_sds_cat_esc` cannot be
  stated in v1.
* `CFL-SDS-PRINTF-SLOT-MOVE-FORMS` (amended): `flb_sds_printf`,
  `flb_sds_cat_utf8` and `flb_sds_snprintf`'s tail, and the measured
  bound-result shape.
* `SLOT-MOVE-RETURN-CODE-SPLIT` (amended): two measured slot movers now
  return a code without needing the split.
* `REALLOC-CO-ACTUAL-TOLERANT-CALLEES` (new): rule 109 also refuses where a
  callee tolerates a source inside the old object (`cfl_sds_cat`); 0 rows
  today.
* Corpus and slice moves of the new declarations are unmeasured on this host.

No existing matrix entry covered `flb_sds` custody; none is retired.
