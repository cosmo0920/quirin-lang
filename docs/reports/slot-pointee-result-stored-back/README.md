# SLOT-POINTEE-RESULT-STORED-BACK

USER DECISION 2026-11-30: launch this card. Base `49f268f62` (main, r104)
with CFL-SDS-PRINTF-SLOT-MOVE-FORMS (`7b157d4c5`, r108) merged, which
registers this follow-up (its amendments apply before this card's). Fluent
Bit 046accf6 (prepared tree `private/fb-046accf6`). The prediction is
[PREDICTION.md](PREDICTION.md), committed before the semantic commit.

## 1. The follow-up

r108 bound `tmp = flb_sds_printf(&s, ...)` as a borrow of `s`'s object
(`resource_return_slot_pointee`, rule 12x). The idiom's next store, `s =
tmp;`, rebound the slot's name to a binding that owns nothing, so the later
`flb_sds_destroy(s)` was refused (`UnknownAlias`), never accused. The entry
was current: nothing in `providers/`, `docs/agents/rules/` or the gateway
read the store back before this card.

## 2. Probe (base)

**Census** (`scripts/census.py`, lexical, `artifacts/census.json`): calls of
`flb_sds_printf`, `cfl_sds_printf` and `flb_sds_cat_utf8` in the 046accf6
tree by how the result is used.

| Shape | tree | tests/ |
|---|---:|---:|
| `R = f(&L, ...); if (!R) ...; L = R;` (stored back, tested) | 90 | 1 |
| stored back, untested | 0 | 0 |
| bound, never stored back | 27 | 6 |
| bound to the slot itself, `L = f(&L, ...)` | 40 | 1 |
| bound over a slot that is not `&NAME` | 54 | 1 |
| discarded | 119 | 7 |
| other (tested in place, returned, stored through a place) | 28 | 0 |

Stored back: `flb_sds_printf` 88 (of the brief's 113 `tmp = flb_sds_printf`
calls outside `tests/`; the rest bind `tmp` and never store it back, or store
it beyond the 60-line window), `cfl_sds_printf` 2
(`src/http_server/flb_http_server_http1.c:368,401`), `flb_sds_cat_utf8` 0.
On the measured routes only `src/flb_task.c::flb_task_running_print`
(fluent-bit-system) holds one; the opt-in current route analyses no unit
holding one.

**Fixtures** (`crates/qcore-c-gateway/tests/slot_move_interior_borrow/slot_pointee_stored_back.rs`,
sixteen shapes over the production modules; probe commit `317aa87c4`):

| Shape | Base | Tip |
|---|---|---|
| idiom, `if (!tmp)` | Unknown (`UnknownAlias s`) | **Safe** |
| idiom, `if (tmp == 0)` | Unknown | **Safe** |
| idiom in a loop (`flb_task_running_print`) | Unknown (also `slot-move-undecided` on the next iteration) | **Safe** |
| idiom twice | Unknown | **Safe** |
| a copy of the result stored back (`q = tmp; s = q;`) | Unknown | **Safe** |
| idiom over `cfl_sds_printf` | Unknown | **Safe** |
| idiom over `flb_sds_cat_utf8` | Unknown | **Safe** |
| `s = tmp` untested | Unknown (`UnknownAlias`) | same |
| `s = tmp` on the NULL arm | Unsafe (`Leak`) | same |
| `s = tmp` after the slot moved again | Unknown (`interior-borrow-ended`) | same |
| `s = tmp`, `tmp` from another slot | Unsafe (`Leak`) | same |
| `s = tmp; use(tmp)` | Unknown (`interior-borrow-ended`) | same |
| `old = s; ...; s = tmp; use(old)` | Unknown (`slot-move-alias`) | same |
| `destroy(s); s = other` | Safe | same |
| `s = other` over the live slot | Unsafe (`Leak`) | same |
| `c = sds_view(s); s = c;` (a rule 12y view) | Unknown (`UnknownAlias`) | same |

The three base accusations are the base's own reading, unchanged: in each,
the slot's object really is no longer named (NULL or another object stored
over it). They are fixture accusations, not upstream findings.

r108's fixture `flb printf bound, stored back into the slot` (the same
idiom) moves from refused to `Safe` with the tip.

## 3. The reading (rule 12x amended in place)

At `L = R` (both plain names): when every borrow record `R` holds is a live
slot pointee result of `L` itself, `R` is proven non-null on the arm, and `L`
holds exactly one live tracked identity, as its identity, that `R` targets,
the instruction is transferred as a no-op. `L` keeps its identity and its one
obligation, other borrows of `L` stay live, and `R`'s borrow ends (a later
read of `R` is refused, `interior-borrow-ended`).

Why it is sound: the slot pointee result is `*s` after the call, or NULL
(C04.3.6). Rule 12y ends the borrow at any change of `L` (a call that may
reach it, a store, a release, a rebinding), so a live borrow means `L` has not
changed since the call. On the non-null arm `R` is therefore `L`'s own value
and the store writes back what `L` holds. Every other store keeps r108's
reading: a possibly-NULL `R`, a borrow of another slot, a rule 12y view (not
the slot's value), a borrow a change ended, or a slot that no longer holds
exactly that identity.

The mark: `Borrow::pointee` is set when the moving call binds the result
(`is_pointee`). An alias copies it with the record. A rule 12y borrowed
result, or a lookup borrow, never has it.

A second, smaller fix was needed for the loop: r108's slot operand records
the bound result's name, and rule 12y's `reads` counted that record as a read
of the destination. A name the store back had ended (`tmp`) therefore could
not be rebound by the next `tmp = f(&s, ...)`. `recorded_results` drops that
mention, as `reads` already drops the destination's own. This only removes a
false read of a name the call writes.

Code: `crates/qcore-c-gateway/src/slot_pointee_stored_back.rs` (pure:
`decide_store_back`, `stored_back_step`, `STORED_BACK_VECTORS`,
`STORED_BACK_TRACE_VECTORS`) and `legacy_slot_pointee_stored_back.rs`
(route G: `is_pointee`, `rewrite`, `recorded_results`). Lean
`QCore.SlotPointeeStoredBack` (fourteen theorems, standard axioms only),
extending `QCore.SlotMoveForms`'s replay with a store-back event whose other
events step exactly as before (`the_forms_events_are_unchanged`). Contract
specification C04.3.6 gains one sentence. No rule id taken (120 unused).

Hook points in shared files:

* `legacy_slot_move_borrow.rs`: the `pointee` field of `Borrow`; its
  constructor in `after`; one loop in `reads`.
* `legacy_lookup.rs`: `pointee: false` in the lookup borrow's constructor.
* `legacy_transfer.rs`: one call to `rewrite` in `transfer`, right after rule
  12y's `before`. It is skipped when a lookup frame resolves the node.
* `legacy_c.rs`: the module declaration. `lib.rs`: the module declaration.
* Tests: one `mod` line in `tests/slot_move_interior_borrow.rs`; one
  expectation in `slot_move_forms.rs`.

## 4. Measurement

Opt-in `current --monkey-linked` and fluent-bit-system, base `49f268f62`
against tip `fcd5f7454` (the semantic commit; `0da715df6` only reformats the
vectors). Each side ran from its own `git archive` tree and release binary
(`scripts/run.sh`, `opt-in-current.sh`, `system.sh`; binaries `583d79c6…`,
`6241eae2…`; digests in `artifacts/digests.sha256`). Pinned routes (`quirin-audit
measure --declared`) cannot run on this host (no `build/cycle19` inputs). They
were not run, and nothing is fabricated.

| Route | Base `49f268f62` | Tip `fcd5f7454` |
|---|---|---|
| opt-in current | 1,223 / 2 / 3,572 / 7 | 1,223 / 2 / 3,572 / 7 |
| fluent-bit-system | 126 / 0 / 318 / 4 | 126 / 0 / 318 / 4 |

Safe / Pending / Unknown / Unsafe. **No row moves on either route, so there
is no Unknown → Safe move to justify.** This matches the prediction.

* Opt-in: one changed row, `lib/ctraces/src/ctr_encode_text.c::ctr_encode_text_create`
  (Unknown on both sides). The lexical gate's `indirect memory access` leaf at
  `:7125` becomes rule 12x's `slot-move-undecided` on `& buf`. This is r108's
  change, recorded byte for byte in its report (its tail admitted). It is not
  this card's: the function stores nothing back. A pre-change run of the merge
  commit was queued for attribution and stopped unrun (the host queue was eight
  deep); r108's own measurement attributes the leaf.
* System: no changed row. `flb_task_running_print`'s leaves are byte-identical:
  `mk_list_size` is uncontracted, there is an indirect access, and the loop's
  `routes`/`tmp` are unresolved identities. These refuse before the store back
  is reached.
* Per-call rows: `artifacts/{optin,system}-{base,tip}-printf.json`; moved and
  changed rows: `artifacts/{optin,system}-{moved.jsonl,changed.txt}`.

Corpus and slice: not measured on this host. The 89 other stored-back calls
lie outside both measured routes.

## 5. Follow-ups

* `SLOT-POINTEE-RESULT-STORED-BACK`: retired (integration-amendments.json).
* Observation, not a new entry: 40 tree calls bind the result to the slot
  itself (`s = flb_sds_printf(&s, ...)`). r108 refuses these
  (`slot-pointee-result-undecided`), and that refusal is right: on failure,
  NULL overwrites the slot's only name. Admitting them would need an
  accusation route, not a no-op.
* `flb_task_running_print` stays `Unknown` on leaves outside this card
  (`mk_list_size`, the loop's unresolved identities).
