# CFL-SDS-PRINTF-SLOT-MOVE-FORMS

USER DECISION 2026-11-29: launch this card to write contracts. Base
`0da0e95c9` (integrate/r101). Fluent Bit 046accf6 (prepared tree
`private/fb-046accf6`). The prediction is [PREDICTION.md](PREDICTION.md),
committed before the semantic commit.

## 1. The follow-up

`CFL-SDS-PRINTF-SLOT-MOVE-FORMS` (registered by CFL-MPACK-EXTERNAL-DECLARATIONS,
amended by FLB-SDS-REALLOC-CONTRACTS) names two forms v1 lacked beside
`resource_slot_moved(s, n)`: a result equal to the slot's pointee after the
call (or NULL), and a borrowed variadic tail. The entry was current: no later
card had discharged either (the loader still refused a tail beside a slot
clause, `cfl_sds_printf` still read its result as `resource_return_none()`,
`flb_sds_printf` and `flb_sds_cat_utf8` were undeclared).

## 2. Probe (base)

The probe commit's fixture module
(`crates/qcore-c-gateway/tests/slot_move_interior_borrow/slot_move_forms.rs`,
38 shapes over the base production modules; a 39th, below, was added with
the tip) pinned:

* a trailing argument of `cfl_sds_printf` or `flb_sds_snprintf` refused by
  the arity gate (`arguments beyond the declared parameters`);
* under `cfl_sds_printf`'s none reading, **`Safe`** for a bound result read
  after the slot's release, stored through a place (`h->text =
  cfl_sds_printf(&s, ...)`), bound over a caller's slot, or handed to the next
  call as its format (`r = cfl_sds_printf(&s, "x"); cfl_sds_printf(&s, r);`,
  which reads `r` after a growth may free it);
* **`Unsafe`** (`Leak`, provisional) for a bound result handed back, or the
  call returned directly: the slot's object leaves through the result, but
  the projection did not see it;
* `flb_sds_printf` and `flb_sds_cat_utf8` uncontracted.

Route rows: the call census (`scripts/printf_rows.py`) finds the four callees
in one analysed unit of either route, `lib/ctraces/src/ctr_encode_text.c`
(opt-in current; 16 `cfl_sds_printf` calls, 6 with a trailing argument, all
discarding the result). The fluent-bit-system route's eight files call none.
At base every `ctr_encode_text.c` row holding a call is `Unknown`, and its
`cfl_sds_printf` leaves are rule 12x's own slot refusals, reached before the
arity gate: the `format_*` helpers also hand `buf` to uncontracted helpers,
so it is not a caller's slot passed through, and `&buf` in
`ctr_encode_text_create` is nullable or unresolved (section 5).

## 3. Vocabulary (contract spec C04.3.6, C04.15; grammar G05)

* **`resource_return_slot_pointee(s)`**: the result is `*s` after the call,
  or NULL, owning nothing; `s` is a slot the same declaration moves, the
  result `ptr<mut, u8>`. Loaded as `SlotMove::result` (skipped when false,
  so every earlier slot move serializes as before); the custody contract's
  result stays `None`. Rejected: without a slot move, naming another slot,
  over a scalar result, beside a second result mode.
* **A borrowed variadic tail beside slot moves**: admitted when slot moves
  are the declaration's only retaining clauses. The plain data tail, and a
  tail beside a derived out slot or any other retaining clause, still reject.

## 4. Gateway (rule 12x amended in place)

Code: `crates/qcore-c-gateway/src/slot_move_forms.rs` (pure: `decide_result`,
`forms_step`, the vectors, `minted_tails`, `named_parameters`) and
`legacy_slot_move_forms.rs` (route G).

* The minted custody contract reads a slot pointee result as rule 12y's
  borrowed result of the slot, so the classifier's derived-result reading
  applies (a store through a place refused, a discarded result binding
  nothing).
* At the call: a discarded result (or one tested in place) binds nothing;
  `r = call(&L, ...)`, `r` a plain name other than `L`, where the table
  moves, binds `r` to `L`'s identity as a borrow with parent `L`. Rule 12y
  ends it at any later move, release, store or rebinding of `L`, or any call
  that may reach it, and a later read of `r` is refused
  (`interior-borrow-ended`); a release or an escape of `r` is refused (it
  owns nothing). Every other use refuses the call
  (`slot-pointee-result-undecided`): stored through a place, returned, bound
  to `L` itself (`path = flb_sds_printf(&path, ...)`, which loses the string
  on failure), bound over a caller's slot or a NULL slot.
* The tail: the minted name carries it (the arity gate and rule 11w read the
  classified callee), and rule 11w's widening reads a withheld slot mover's
  arity. The co-actual refusal reads every actual, the tail's included.
* A borrow of the slot read by the call that moves it (`cfl_sds_printf(&s,
  "%s", r)`, `cfl_sds_printf(&s, r)`) refuses the call (`slot-move-alias`)
  before the call ends the borrow; without this hook the fixture read
  `Safe` (checked by disabling it).

Each decision only adds refusals to rule 12x's table (`QCore.SlotMoveForms`,
fifteen theorems, standard axioms only).

Hook points in shared files: `SlotOperand::Move::result`, the co-actual
loop of `slot_operands`, the end of the move arm of `apply`, one call in
`before` and one `or_else` in `after` (`legacy_slot_move_borrow.rs`);
`retaining_environment` and the `ContractCall` arm of `retaining_call`
(`legacy_retained_by.rs`); the tail sets (`legacy_c.rs`); the declared arity
in `variadic_tail_lowering` (`legacy_variadics.rs`); `SlotMove::result`
(`qcore-schemas`), one constructor in `slot_move_summary.rs`; the loader's
result match, the slot-result check, the retention guard and
`slot_move::declaration` (`contract_loader.rs`, `contract_slot_move.rs`).

## 5. Declarations, pins and locks

| Callee | Body (046accf6) | Declared |
|---|---|---|
| `cfl_sds_printf` | `lib/cfl/src/cfl_sds.c:391-452`: returns `s` (stored in `*sds` at `:440`) or NULL | slot move `nullable`, borrowed tail, `resource_return_slot_pointee(sds)` (was `resource_return_none()`, no tail) |
| `flb_sds_printf` | `src/flb_sds.c:328-379`: returns `s` (= `*sds`) or NULL | slot move `nonnull`, borrowed tail, slot pointee result (new) |
| `flb_sds_cat_utf8` | `src/flb_sds.c:283-326`: returns `s` (= `*sds`) or NULL | slot move `nonnull`, slot pointee result (new) |
| `flb_sds_snprintf` | `src/flb_sds.c:397-420` | borrowed tail added |

`providers/contracts.py sync`: cfl `sds_lifetime.qv` 178 → 179 clauses
(`cfl_sds_printf` 5 → 6); fluent-bit `sds_lifetime.qv` 15 → 17
declarations, 61 → 74 clauses (`flb_sds_snprintf` 6 → 7, two new six-clause
declarations); reviewed in the semantic commit. `quirin-audit pin` at
046accf6 (`scripts/pin.sh`, tip binary): the changed texts void
`cfl_sds_printf`'s and `flb_sds_snprintf`'s earlier identities (no checkout
of 66910c10 or 34155955 on this host, so none is re-recorded there);
`--check` exits 0 for cfl and 1 for fluent-bit naming only the three
pre-existing not-in-force entries (`flb_config_set_program_name`,
`flb_tail_config_destroy`, `flb_tail_file_remove`); `--verify-contracts`
exits 0.

## 6. Measurement

Opt-in `current --monkey-linked` and the fluent-bit-system route, base
`0da0e95c9` against tip `c24a7621b`, each from its own `git archive` tree
and release binary (`scripts/run.sh`, `opt-in-current.sh`, `system.sh`;
binaries `06cd71fa…` and `997ead62…`; report digests in
`artifacts/digests.sha256`). Pinned routes (`quirin-audit measure
--declared`) cannot run on this host (no `build/cycle19` inputs): not run,
nothing fabricated.

| Route | Base | Tip `c24a7621b` |
|---|---|---|
| opt-in current | 1,223 / 2 / 3,572 / 7 | 1,223 / 2 / 3,572 / 7 |
| fluent-bit-system | 126 / 0 / 318 / 4 | 126 / 0 / 318 / 4 |

Safe / Pending / Unknown / Unsafe. **No row moves on either route; no
Unknown → Safe move to justify.**

* Opt-in: one changed row, `ctr_encode_text.c::ctr_encode_text_create`
  (Unknown on both sides). At `cfl_sds_printf(&buf, "     - schema_url:
  %s\n", resource_span->schema_url)` the base leaf was the lexical gate's
  `indirect memory access` on the trailing member read; the tip admits the
  tail and the call reaches rule 12x's table, which refuses `&buf`
  (`slot-move-undecided`: `buf` is nullable there). Leaf-only, and not
  predicted (the prediction said no changed row: it missed that the lexical
  gate, not the slot reading, refused that one call first).
  `artifacts/optin-changed.txt`.
* System: no changed row. **The prediction's census was wrong**: the route's
  `src/flb_task.c` (both units) calls `flb_sds_printf` in
  `flb_task_running_print` (`:526`, two trailing arguments, result bound,
  then `routes = tmp`). Its base row carries no `flb_sds_printf` leaf (the
  loop's unresolved `routes`/`tmp` identities and `mk_list_size` stand
  first), and the tip row's leaves are byte-identical; the fixture `flb
  printf bound, stored back into the slot` pins how the tip reads the shape
  (refused, never accused: `SLOT-POINTEE-RESULT-STORED-BACK`).
* Per-call rows of both routes: `artifacts/{optin,system}-{base,tip}-printf.json`
  (`scripts/printf_rows.py`).

A first tip run (from the semantic commit before the pin commit, binary
`1373a54e…`) found every `ctr_encode_text.c` `cfl_sds_printf` leaf replaced
by `contract-pin-mismatch` (the changed contract text voids its 046accf6
identity until it is re-pinned). It was discarded as validation evidence,
its system half stopped; its opt-in report digest is kept in
`artifacts/digests.sha256`. A one-unit probe (`scripts/one_unit.sh`,
`ctr-text-selection.json`) before and after the pin gave the same single
leaf change as the full tip run.

Corpus and slice: not measured on this host. Fluent Bit units that bind
`flb_sds_printf`'s result (`flb_signv4.c`, `flb_config_map.c`,
`flb_aws_msk_iam.c`, the HTTP client and server, `in_calyptia_fleet`, ...)
lie outside both measured routes.

## 7. Follow-ups

* `SLOT-POINTEE-RESULT-STORED-BACK` (new): `tmp = flb_sds_printf(&s, ...);
  if (!tmp) ...; s = tmp;` (113 `tmp = flb_sds_printf` calls in the tree)
  is refused because `s` is rebound to the borrow; reading the non-null store
  as keeping the slot's identity is the next sound step.
* Observation, not a new entry: rule 11w's tail widening is a statement
  fallback, so a slot mover with a trailing argument inside a condition
  (`if (!cfl_sds_printf(&s, "%s", v))`) is refused by the condition reader;
  without a trailing argument the tested call is admitted (fixtures).
* `CFL-SDS-PRINTF-SLOT-MOVE-FORMS`: retired (integration-amendments.json).
* Corpus and slice moves of the four declarations are unmeasured on this
  host.
