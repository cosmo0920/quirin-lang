# HANDOFF-STORED-RETURN-OBJECT-TYPE

USER DECISION 2026-12-02: "land r116 and r117, clean up after, and launch
HANDOFF". Registered by
[RELATIONAL-STORED-RETURN-OBJECT-TYPE](../relational-stored-return-object-type/README.md)
(§5). Base main `7a151e783` (r116) merged with that card's tip `7a3ad3a94`
(merge `6f2a04642`; only the generated `docs/reports/README.md` conflicted,
resolved by `scripts/build_docs_index.py`). Probe `33445a48d`, prediction
[PREDICTION.md](PREDICTION.md) `0bd6e31e3`, semantic commit `56bd5525d`
(measured tip), Clippy follow-up `642e8a46e` (dead code only; no text or
verdict changes).

## 1. Probe: no false `Safe`

`crates/qcore-c-gateway/tests/relational_postconditions.rs` gained two
synthetic hand-off declarations (`HANDOFF_CONTRACTS`, trusted test
assumptions): `hx_poll` hands `op` to its callback on every result but
`HX_PASS` (0), `hx_keep` on `HX_HANDLED` (1) only. Their result type
`hx_res_t` has a negative enumerator, so it is `int` under both ABIs, and
the contract says `i32`. The probe stored their result in eleven object
types (`char`, `signed char`, `unsigned char`, `short`, `unsigned short`,
`unsigned`, `_Bool`, `int`, `long`, `long long`, and the result's own
`hx_res_t`), each spelled directly and through a typedef. Each object was a
local, a parameter or a file-scope object. The forms were stored, written,
and (locals only) declared. There were nine tests: `== HX_PASS`, `== 0`,
`!= 0`, `< 0`, `>= 0` and `== -1` on `hx_poll`; `== HX_HANDLED`, `!= 1`, and
`== 1` then `== 0` on `hx_keep`. That makes 1,386 real-Clang rows.

**Result at the merged base: 8 `Safe`, 1,378 `Unknown`, no `Unsafe`.** The
eight `Safe` rows are exactly `hx_res_t`, directly and through a typedef,
as a local or file-scope object, stored, and tested against the guard's own
enumerator (`rc = hx_poll(q, op); if (rc == HX_PASS) q_free(op);` and the
`hx_keep` analogue). None of them converts the value. So **no shape is
`Safe` where the converted value selects the other class.** Why:

* A hand-off's guard constant must be an enumerator of the callee's result
  type (`handoff_branch::resolve`), so the result is always an enumeration,
  never a plain integer type.
* The calling body's reading (`handoff_branch::direct_admission`, rule 12m as
  amended by HANDOFF-DIRECT-CALL-READING) refuses every site whose result
  is stored through any conversion Clang writes (`Site::result_converted`).
  Storing an enumeration into any other type (`char` … `long long`, `_Bool`,
  `unsigned`) is an `IntegralCast` or `IntegralToBoolean`. Only an object of
  the identical type has no cast.
* A parameter object is not a `VarDecl` to `result_variable`, so the body
  never compares "the result" there; it refuses.
* The written form (`if ((rc = f(…)) == K)`) and the declared form (`T rc
  = f(…);`) never reach the split: Clang's `compared` does not see the
  comparison through the assignment, and rule 12m has no declaration split.
  Both refuse whatever the type.
* `== -1`, `< 0` and `>= 0` never split: a negative constant is refused by
  `handoff_direct::read_test`, and `0` against `!= PASS` reaches both
  owners on one edge.

Before the change, the refusals were: 858 "unmodeled call … in branch
condition" (no reading), 264 "does not compare the result", 132
`callback-handoff-unbranched`, 120 "stored through a conversion" and 4 "not
tested where it stands".

**Census.** The provider declares four hand-off callees (librdkafka
`rd_kafka_poll_cb`, `rd_kafka_txn_op_send_offsets_to_transaction`,
`rd_kafka_admin_worker`,
`rd_kafka_topic_partition_list_query_leaders_async_worker_op_cb`). The
046accf6 source stores a direct call's result four times, all from
`rd_kafka_poll_cb` and all into a local `rd_kafka_op_res_t res`, the
callee's own result type:

| function | test | rule 12m reads a test |
|---|---|---|
| `rd_kafka_q_serve_rkmessages` | `res == KEEP \|\| res == HANDLED` | no (two comparisons) |
| `rd_kafka_consume0` | `res == RD_KAFKA_OP_RES_PASS` | yes |
| `rd_kafka_consumer_close0` | `res == RD_KAFKA_OP_RES_PASS` | yes |
| `rd_kafka_background_queue_serve` | `res == HANDLED \|\| res == YIELD` | no |

On the routes (`scripts/handoff_rows.py`, [census.json](census.json)), all
four functions are `Unknown` at the base, the merged base and the tip, for
reasons that do not change. `rd_kafka_consume0` and
`rd_kafka_consumer_close0` carry no hand-off leaf. The two disjunction sites
carry `callback-handoff-unbranched` on the opt-in current route, and the
fluent-bit-system route reaches none of them. **No `Safe` row rests on a
hand-off reading of a stored result, and none depends on a non-admitted
type.**

## 2. Change (`56bd5525d`)

**Rule 12m, amended in place.** Reserved id 134 was not used. The text is
in `docs/agents/rules/12m.md`, under "Amendment
(HANDOFF-STORED-RETURN-OBJECT-TYPE …)".

* **The shared predicate, widened only for this reading.**
  `relational_object_type.rs` gains:
  * `spellings_identical`: equal resolved spellings with a top-level `const`
    ignored, never `volatile` or `_Atomic`;
  * `handoff_spellings_hold`: `spellings_hold` or `spellings_identical`.

  `holds_every_value` and `spellings_hold` are unchanged, so rule 11r(11)
  admits exactly what it did. The identical type is needed because a
  hand-off result is an enumeration, which the predicate never ranks.
  Applying `holds_every_value` alone would refuse the sound identical-type
  stores: the 8 probe rows, `tests/handoff_direct_call.rs`'s
  `stored_next`, and the librdkafka `res` sites.
* **The same Clang reader, shared rather than copied.**
  `legacy_relational_object_type.rs` now exposes `unheld(…, admit)`, which
  returns `Unheld::{NotShown, Type{object, returned}}`, and
  `Parser::stored_object_unheld`. Rule 11r(11)'s `stored_object_refusal` is
  that reader under `spellings_hold`, and its text is byte-identical to
  before. The module is mounted `pub(super)` so the hand-off route can
  reach it.
* **The hand-off hook.** The new module `legacy_handoff_stored_object.rs`
  defines `Parser::handoff_stored_object`. It is called first in
  `handoff_edges` whenever the test is `(NAME = f(…))`. If a store is not
  shown, or its type is not admitted, the reading refuses
  `callback-handoff-direct`: "…, and its result is tested through `rc` of
  type `char`, which does not hold every value of its return type
  `hx_res_t` unchanged". The existing `direct_admission`, including
  `result_converted`, still follows.

**Hook points in shared files:**

* `legacy_handoff_direct.rs`: the `mod stored_object` declaration, and 5
  lines at the top of `handoff_edges`.
* `legacy_relational_post.rs`: `mod object_type` becomes `pub(super) mod
  object_type`.
* `legacy_relational_object_type.rs` and `relational_object_type.rs`
  (RELATIONAL-STORED-RETURN-OBJECT-TYPE's modules): the refactor and
  additions above.

**Tests.**

* `a_stored_handoff_result_is_read_only_through_an_object_of_its_type`, in
  `tests/relational_postconditions.rs`, replaces the probe over the same
  1,386 rows. It pins:
  * exactly the eight `Safe` rows;
  * no `Unsafe`;
  * the type-naming refusal on the 240 rows that reach the split (a local
    or file-scope stored object other than `hx_res_t`, with a non-negative
    constant).
* Unit tests:
  * `the_handoff_admission_reads_the_same_stores`
    (`legacy_relational_object_type.rs`);
  * `the_handoff_vectors_match_the_lean_table`
    (`relational_object_type.rs`), 20 rows. It reads the Lean file and
    compares the rows textually.
* Rule 11r(11)'s tests and `tests/handoff_direct_call.rs` pass unchanged.

**Model independence.** The fixture includes nothing, and its contracts
are inline. `hx_res_t` has the enumerator `HX_ERR = -1`, so its
compatible type is `int` under the Itanium and MSVC ABIs alike, matching
the contract's `i32`. The object types have one width and signedness on
LP64 and LLP64, with two exceptions:

* plain `long` is signed and at least `int`;
* plain `char` may be either signedness.

Every object other than `hx_res_t` refuses on both models, so no
expectation depends on either. The LLP64 scan
(`llp64_fixture_scan.py --stdin` over `git diff --name-only
7a151e783...HEAD -- '*tests*'`) exits 0: 0 counted, 9 found, and the two
`hx_res_t` hits are bound to `i32`.

**Lean.** `proof/QCore/HandOffStoredReturnObjectType.lean` is audited by
`proof/AuditHandOffStoredReturnObjectType.lean`. Its theorems:

* `holds_refl`;
* `handoff_holds_is_holds`: on integer types the identical type adds
  nothing to `holds`;
* `identical_test_agrees` and `handoff_admitted_test_agrees`: both via
  `RelationalStoredReturnObjectType.admitted_test_agrees`;
* `refused_objects_are_refused`: rule 11r(11)'s counterexamples, refused
  here too;
* `stored_edge_is_returned_edge` and `a_stored_split_is_sound_per_class`:
  the stored test's edge is the returned value's, so
  `HandOffDirect.the_split_state_is_sound_per_class` applies;
* `handoff_vectors_hold`: bound to the Rust table;
* `shared_admissions_are_kept`: every row 11r(11) admits is admitted here.

There are no placeholders and no project axioms.

## 3. Other readers of `(NAME = f(…))`

* **The rewrite and the test reader.** `stored_returns_with` has two call
  sites, `Rewrite::Relational` (11r) and `Rewrite::HandOff` (12m).
  `relational_post::read_test` (`CallTest.assigned`) is consumed only by
  `relational_edges` (11r, checked by (11)) and `handoff_edges` (12m,
  checked now). No other reader exists.
* **Rule 12s forwarding** (`legacy_relational_forwarding.rs`). It reads
  only `return f(ARGS);`, and it requires the function's result type to be
  spelled exactly as each forwarded callee's (`declared_result_words`). No
  stored object is involved, and no conversion is admitted.
* **Rule 38e result sets** (`null_deref/range.rs`, `assigned`). A local's
  set is the union of the values assigned to it, read through
  `strip_preserving`, which passes an `IntegralCast` only when the target
  range contains the source range. A narrowing store is read as the type's
  whole range, so the type is already checked. The rest of the rule 38
  family reads descriptor-cell members, not a stored call result.
* **Slot-move forms** (`slot_move_forms.rs`). The slot-pointee result is a
  pointer borrow, and every other use refuses. A status-witnessed out slot
  is rule 11r's and is checked by (11).
* **Rule 12m's other forms.** All refuse whatever the type, and none is a
  soundness gap:
  * the declared form (`T rc = f(…);`): 12m has no declaration split;
  * the written form: Clang's `compared` does not see through the
    assignment;
  * a parameter object: it is not a `VarDecl` to `result_variable`.

No bypassing reader was found, so none is registered.

**Staleness.** The registered entry said "Unprobed … if any is Safe, apply
…". Probing showed that HANDOFF-DIRECT-CALL-READING's `result_converted`
had already closed the unsound shapes. The entry's premise, that the
reading had no type check, was stale in that sense. The shared check is
applied anyway, as the brief asks.

## 4. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 7a151e783
--out private/gate` ran on `642e8a46e` (the semantic commit plus the
Clippy fix) and exited 0 with 8 steps ([gate.json](gate.json)):

* submodules: 1.
* fmt: 0.
* clippy (`--all-targets -D warnings`): 0.
* Rust suite: 731 units, 777 summaries; 10,734 passed, 0 failed, 25
  ignored.
* Both reevaluation examples: 0.
* Lean (`check_lean_audits.py`, all): 574 audits.
* Python: 844 tests.

No test failed at the base.

Windows-target Clippy was run through `gate_slot.py build` on `642e8a46e`:
`CARGO_TARGET_DIR=private/win-target cargo clippy --workspace --all-targets
--target x86_64-pc-windows-msvc --keep-going -- -D warnings`. It exited 0.
Its first run, on `56bd5525d`, exited 101: `legacy_relational_object_type::refusal`
was dead code once the 11r path went through `unheld`, which host Clippy
also rejects. `642e8a46e` fixed it.

## 5. Measurement

Each side ran from its own `git archive` tree and release binary over
`private/fb-046accf6`, through `scripts/run.sh` and `gate_slot.py`. The
opt-in current route used CFL-SDS-PRINTF-SLOT-MOVE-FORMS' `opt-in-current.sh`,
and the fluent-bit-system route used FB-RETRY-OR6-ELEMENT-IDENTITY's
`system.sh`. Totals, moves and leaf changes came from
RETURN-FAMILY-UNTRACKED-MEMBER-CAST's `totals.py`, `moved.py` and
`changed_rows.py`.

| route | base `7a151e783` S / P / U / Unsafe | merged `6f2a04642` | tip `56bd5525d` | moved rows | rows with changed leaves |
|---|---|---|---|---|---|
| opt-in current | 1,223 / 2 / 3,571 / 8 | 1,223 / 2 / 3,571 / 8 | 1,223 / 2 / 3,571 / 8 | 0 (base→merged, merged→tip, base→tip) | 0 (all three pairs) |
| fluent-bit-system | 128 / 0 / 316 / 4 | 128 / 0 / 316 / 4 | 128 / 0 / 316 / 4 | 0 | 0 |

Every build and route exited 0. The prediction (`none` on both routes, no
leaf change) held. No Unknown→Safe move needs justifying, and no
Safe→Unknown move occurred. On both routes, `handoff_rows.py`'s output is
byte-identical at the base and the tip.

SHA-256 of the route reports and release binaries: [sha256.txt](sha256.txt).
Raw outputs stay in `private/m/`.

The pinned routes (`quirin-audit measure --declared`) cannot run on this
host. They were not run, and nothing is claimed for them.

## 6. Follow-ups

* `HANDOFF-STORED-RETURN-OBJECT-TYPE` is **retired** (discharged above).
* No new follow-up.
* RELATIONAL-STORED-RETURN-OBJECT-TYPE's amendments register this card's
  entry and apply at r117. Until then, this card's `apply_amendments.py
  --check` refuses the retirement with "no registered follow-up has this
  id". With those amendments applied first, on a scratch `git archive`
  root, it passes (exit 0); that root was then discarded.

## Increment paragraph

See `integration-amendments.json` (`increment_paragraph`).
