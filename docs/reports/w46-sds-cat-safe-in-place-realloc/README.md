# W46-SDS-CAT-SAFE-IN-PLACE-REALLOC: in-place reallocation through a slot

Card W46-SDS-CAT-SAFE-IN-PLACE-REALLOC (user decision 2026-11-28). Base
`1e7b9a0f1` (integrate/r91). Commits: probe `1ef6aa346`, prediction
`6f0d7523d` ([PREDICTION.md](PREDICTION.md)), semantic `24e48ad4c`, then
these records.

**Published property and scope.** Custody (`c.custody`) on the opt-in
current route. The card amends gateway rule 12x in place and the contract
specification's C04.15. It adds no clause and no property, and changes no
provider contract.

## 1. The follow-up was already discharged

The brief asks for a resource v1 item for reallocation through an out slot,
and for `cfl_sds_cat_safe` to be declared with it. Both landed with card
SLOT-MOVE-AND-INTERIOR-BORROW (2026-10-08). That was after the CG24 re-measure
that the matrix entry quotes, and the card did not retire the entry.

* **The vocabulary:** `resource_slot_moved(s, n)` (C04.15, grammar G05,
  rules 12x and 13a, `QCore.SlotMove`). It has the brief's meaning:
  * the slot keeps one obligation;
  * on success the possibly new object stays under that obligation;
  * on failure the original stays owned;
  * every other name of the old object is invalidated, so a later read is
    refused (`slot-move-alias`, `Unknown`, never accused);
  * a slot whose object the caller does not own alone is refused
    (`slot-move-undecided`).
* **The declarations:** `cfl_sds_cat_safe` and `cfl_sds_printf` in
  quirin-provider-cfl `cfl/sds_lifetime.qv`, and ctraces' `sds_cat_safe`.
  All three are pinned at `66910c10` and `046accf6` (`contracts.lock`).
  `cfl_sds.h:68-79` has no other `cfl_sds_t *` slot, so the brief has no
  further cfl reallocator to declare.
* **The base run** (opt-in current, `1e7b9a0f1`,
  [scripts/sds_rows.py](scripts/sds_rows.py)):
  * `format_metric_type`, `append_bytes_value` and `sds_cat_safe` are Safe;
  * the four `ctr_encode_text.c` formatters (`format_bool`, `format_double`,
    `format_int64`, `format_string`) are Safe, which is
    CTRACES-FORMATTER-CHAIN's discharge;
  * no leaf says `call to uncontracted function cfl_sds_cat_safe`.
* **What still names a slot mover** (31 Unknown rows,
  [artifacts/slot-leaves-base.txt](artifacts/slot-leaves-base.txt)):
  * 156 leaves are a slot that is neither `&NAME`, a passed-through caller's
    slot, nor NULL: a formal slot also handed to an undeclared static
    helper, or a member slot `&o->buf`. This is SLOT-MOVE-SUMMARY-INFERENCE
    and SLOT-MOVE-FIELD-SLOT.
  * 9 leaves are `slot-move-undecided`.

## 2. Probe: the slot shapes at base

`tests/slot_move_interior_borrow/in_place_realloc.rs` is a module of the
existing rule-12x target, so no new test binary is added. Commit `1ef6aa346`
pins these base verdicts over the synthetic `sm_cat` and the production
declaration:

| Shape | Base |
| --- | --- |
| owned slot reallocated twice, then released; failure arm (tested or a branch) | Safe |
| old alias (exact, interior `b + 1`, after a move on one branch, on a loop's next iteration) read after the call | Unknown, `slot-move-alias` |
| old pointer held by a local struct member, an array element, a static object | Unknown, `slot-move-undecided` |
| slot object borrowed (`sm_child`), lazily created child, interior, literal, released, possibly NULL beside a live object | Unknown, `slot-move-undecided` |
| reached through a formal the caller does not own (`&s` of a by-value formal, a local copied out of `*buf`) | Unknown, `slot-move-undecided` |
| member slot `&o->p`, `&o.p` | Unknown (refused at the indirect-access gate before the slot is read) |
| production `cfl_sds_cat_safe(&str, ".0", 2)` (`cmt_encode_prometheus.c`'s shape) then returned or released | Safe |
| production old string read after the call | Unknown, `slot-move-alias` |
| **an actual of the same call naming the slot's object**: `sm_cat(&b, b)`, `sm_cat(&b, old)` with `old = b` | **Safe** |

The last row is unsound. The aliases of the old object die at the call on
every outcome, and the callee may read its other parameter after it has
freed the slot's object. For a generic slot move the declaration does not
say whether it does. `cfl_sds_cat` at `046accf6` happens to rebase a source
that lies inside its buffer (`cfl_sds.c:310-326`), but the vocabulary
cannot state that. A cast of the alias, `sm_cat(&b, b + 1)` and
`sm_cat(buf, *buf)` were already refused by the general actual reader.

## 3. The amendment (rule 12x, in place)

The new logic sits where rule 12x's table moves: `&L` holds one identity
that no structure holds.

* Every identifier mentioned in the call's other actuals is read, at any
  depth: inside a cast, a parenthesis, an arithmetic expression or a nested
  call.
* If one of those names is bound to the slot's identity, the call is
  refused as `slot-move-alias`. The description names the actual. The
  result is `Unknown`, never an accusation.
* A caller's slot that is only passed through is unchanged, because nothing
  moves in that body.

The decision is `decide_co_actuals` in
`crates/qcore-c-gateway/src/slot_move_co_actual.rs`, with `co_actual_call`,
`CO_ACTUAL_VECTORS` and `CO_ACTUAL_TRACE_VECTORS`. It composes after the
table and only ever turns a move into a refusal; the unit test
`the_amendment_never_admits_what_rule_12x_refused` checks this over every
table row. C04.15 item 2 states the same rule. The rule text is
[12x](../../agents/rules/12x.md).

Hooks in shared files:

* `legacy_slot_move_borrow.rs`:
  * `SlotOperand::Move` gains `co_actuals` (serde default, skipped when
    empty);
  * `Parser::slot_operands` fills it;
  * the move arm of `apply` decides.
* `lib.rs`: the module line.

**Tests** (`in_place_realloc.rs`,
`an_actual_of_the_moving_call_naming_the_old_object_is_refused`):

* refused: the slot itself, an alias, and a cast of an alias;
* Safe: another object, and an alias rebound away before the call;
* refused: the production self-append `cfl_sds_cat_safe(&str, str, 1)`.

## 4. Lean

`QCore.SlotMoveCoActual` is registered in `AuditSlotMoveCoActual.lean` and
imported by the generated `QCore.lean`. It has no placeholder and no project
axiom; the audited theorems use only `propext`, `Classical.choice` and
`Quot.sound`. The 11 audited theorems:

* about the decision:
  * `an_aliased_call_never_moves`
  * `no_aliased_actual_changes_nothing`
  * `the_amendment_never_admits_more`
  * `a_move_needs_one_unshared_identity_and_no_aliased_actual` (composed with
    `QCore.SlotMove.decideSlot`)
* about the replay over `QCore.SlotMove.State`:
  * `a_call_handing_the_callee_an_alias_is_refused`
  * `the_slot_read_at_its_own_call_is_refused`
  * `a_safe_call_hands_the_callee_no_alias`
  * `an_unaliased_call_is_the_move`
  * `a_safe_call_keeps_the_slot_and_its_obligation`
* the vectors shared with Rust:
  * `co_actual_vectors_hold`
  * `co_actual_trace_vectors_hold`

## 5. Measured

**Census.** [scripts/coactual_scan.py](scripts/coactual_scan.py) counts
every `MOVER(&L, ...)` call of the three slot movers in the prepared tree
(`046accf6`): 35 calls, none whose other actuals name `L`
([artifacts/coactual-census.txt](artifacts/coactual-census.txt)).

**Opt-in current route** (`--monkey-linked`, `private/fb-046accf6`). Each
side ran from its own `git archive` tree with its own release binary, under
`scripts/gate_slot.py audit`. The scripts are FB-RETRY-OR6-ELEMENT-IDENTITY's
`run.sh` and `opt-in-current.sh`, with the worktree changed and the archived
`opt_in_providers.py` path.

| | base `1e7b9a0f1` | tip `24e48ad4c` |
| --- | --- | --- |
| binary | `562f3da3…` | `b8b40bef…` |
| Safe / Pending / Unknown / Unsafe | 1,221 / 2 / 3,574 / 7 | 1,221 / 2 / 3,574 / 7 |
| report | `ee7b6630…` | `f6c1dc9c…` |

* `moved.py`: no status move.
* `changed_rows.py`: no row whose status or leaves changed.
* The two reports differ only in the revision, path and environment digests
  they embed. This is exactly the prediction.
* No Unknown → Safe move, so nothing needs justifying.
* The system and tail-pause routes are not affected: their slot-moving calls
  are within the census, which found no hit. They were not run.

**Pinned routes** (`quirin-audit measure --declared`) need inputs this host
does not have. They were not run, and no figure stands for them.

## 6. Ledger

[integration-amendments.json](integration-amendments.json) retires two
entries. Neither was ever retired by the card that discharged it.

* W46-SDS-CAT-SAFE-IN-PLACE-REALLOC: discharged by
  SLOT-MOVE-AND-INTERIOR-BORROW, and confirmed here.
* CTRACES-FORMATTER-CHAIN: discharged by SLOT-MOVE-AND-INTERIOR-BORROW
  together with the snprintf half from W43-LIBC-PRINTF-FAMILY.

## Increment paragraph

The amendments file carries it, to be prepended by the integrator.

**W46-SDS-CAT-SAFE-IN-PLACE-REALLOC** (gateway rule 12x amended in place,
contract specification C04.15 amended, Lean `QCore.SlotMoveCoActual`). The
follow-up was already discharged by SLOT-MOVE-AND-INTERIOR-BORROW
(`resource_slot_moved`, `cfl_sds_cat_safe` declared and pinned at both
revisions). The base run has the three sole-blocked functions and the four
ctraces formatters Safe. One unsound shape is now refused: an actual of the
moving call that names the slot's own object (`slot-move-alias`, `Unknown`).
Opt-in current base against tip: no status move and no changed row.
W46-SDS-CAT-SAFE-IN-PLACE-REALLOC and CTRACES-FORMATTER-CHAIN are retired.

## Follow-ons

* **SLOT-MOVE-SUMMARY-INFERENCE** (open, unchanged): 156 leaves at base on
  this route.
* **SLOT-MOVE-FIELD-SLOT** and **CFL-SDS-PRINTF-SLOT-MOVE-FORMS** (open,
  unchanged).
* A passed-through caller's slot reads its other formals as distinct from
  `*slot` (`void g(char **buf, char *t) { sm_cat(buf, t); }` is Safe). This
  is the formal-distinctness premise every body verdict rests on. No
  same-unit caller relies on it: a caller passing `&b` to `g` is refused at
  the unmodeled formal address. Recorded, not registered.
