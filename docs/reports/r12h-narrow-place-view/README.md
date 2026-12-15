# R12H-NARROW: rule 12h (3)'s place-view table narrowed to rule 10k's FL-05 table

Card R12H-NARROW, branch `card/r12h-narrow-place-view`, base `7990ad584`
(main with FQ batch 3). USER DECISION 2026-12-14: "Yes, make a card to narrow
rule 12h (3)". Prediction committed first ([PREDICTION.md](PREDICTION.md),
`64c4b48f7`); implementation `f2520b166`.

## 1. The divergence

Hook H-U (`legacy_cast_semantics.rs::uncast_value_statement`) is asked last,
for a statement every older route refused. Round 3 of
CG10-INDIRECT-ACCESS-SOLE-RESIDUALS let it remove a view of a member-chain
place at a call actual (`place_view_at_actual`), for every identity-preserving
class (`byte-view`, `typed-view`, `punned-view`, `qualifier`) with no
`volatile`/`_Atomic` result, whatever the pointee. Rule 10k's FL-05 amendment,
which reads the same position through the typed call-actual reader, admits
only `byte-view`, `typed-view` and `qualifier`, with no `volatile`/`_Atomic`
pointee on either side and a positively classified pointee (`void` or a
character type, a builtin scalar, a tagged `struct`). So, through
`struct t *t`, `d_len((mtx_t *)t->data)` (a union pointee) and
`d_len((int *)t->next)` (a punned view) were `Safe`, while through `t_t *t`
they were `Unknown` after the FQ3 integration fix (`901401725`; FQ-12's
report, "Integration fix (FL-05 cast boundary)").

## 2. The change

`place_view_at_actual` now decides with FL-05's classifier: one shared
function, `typed_actual_cast_sizeof::actual_cast_input` (new: the cast's
class in rule 12h's table and both spellings, read exactly as
`peel_pointer_actual` reads each link), then FL-05's own
`admit_pointer_cast_actual`, at a `Borrowed` reading (the reading the typed
actual reader uses; the callee's declared position is applied by the lowering
of the uncast statement, as before). `place_view_removed` is FL-05's decision
and the two premises H-U adds (a call actual, a member-chain place). The table
is shared, not copied. The plain-name arm of H-U (`removable`'s
`named_operand` case), hook H-U0 (`hides_an_identity`) and rule 71a's
returned views are unchanged (section 6).

Files:

- `crates/qcore-c-gateway/src/typed_actual_cast_sizeof.rs`: `actual_cast_input`
  (additive; `peel_pointer_actual` is untouched).
- `crates/qcore-c-gateway/src/legacy_cast_semantics.rs`: `place_view_at_actual`
  and `place_view_removed` decide with FL-05's input; `PLACE_VIEW_VECTORS` is
  11 rows over (class, pointee, qualified, call actual, member place).
- `proof/QCore/CastActualPlace.lean`, `proof/AuditCastActualPlace.lean`: below.
- `crates/qcore-c-gateway/tests/r12h_narrow_place_view.rs` and its lock (new,
  15 cases).
- `crates/qcore-c-gateway/tests/typedef_alias_actual.rs` and its lock: the
  keyword-base union control is now asserted refused and re-pinned.
- `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`,
  `tests/support/rule_entry_points.rs`: two rule 12h cases.
- `docs/agents/rules/12h.md` (amendment), `docs/agents/rules/10k.md` (one
  cross-reference sentence under FL-05's amendment); `docs/agents/gateway.md`
  regenerated.

## 3. Lean (`QCore.CastActualPlace`, audited)

The module now imports `QCore.TypedActualCastSizeof` and defines the narrowed
`placeViewRemoved cast callActual memberPlace :=
admitPointerCastActual cast && callActual && memberPlace`; round 3's table is
kept as `placeViewRemovedRound3` only to state the refinement.

| theorem | states |
|---|---|
| `place_view_vectors_hold` | the 11 rows of `PLACE_VIEW_VECTORS` (restated) |
| `the_table_is_the_typed_actual_table` (new) | at a call actual of a member place the table is `admitPointerCastActual` |
| `only_a_call_actual_is_uncast` (restated) | no other position removes a member-place view |
| `a_punned_view_is_never_removed` (new) | a `punned-view` is never removed, at any position, pointee or qualifier |
| `an_unclassified_pointee_is_never_removed` (new) | a pointee FL-05 classifies `other` (a union, an opaque or untagged record typedef, a pointer, a function) is never removed |
| `a_qualified_view_is_kept` (restated) | a `volatile`/`_Atomic` pointee on either side is never removed |
| `the_narrowed_table_refines_round_3` (new) | whatever the narrowed table removes, round 3's removed (its result-side qualifier is one FL-05 counts): only admissions are removed |
| `a_removed_view_is_the_place` (unchanged) | a removed view keeps the place's identity (`view_preserves_identity`) |

Rust binding: `place_view_tests::the_decision_vectors_are_the_rust_decisions`
asserts every row of `PLACE_VIEW_VECTORS` against `place_view_removed`; the
Lean list is the same 11 rows, decided by `decide`.

## 4. Moved pins and locks (base `7990ad584` vs tip `f2520b166`)

| lock / pin | case | base | tip |
|---|---|---|---|
| `typedef_alias_actual.verdicts.lock` | `cast_union_pointee_keyword_base` | `Safe`, no diagnostic | `Unknown`, the gate's refusal |
| `r12h_narrow_place_view.verdicts.lock` (new) | `keyword_base_union_pointee` | `Safe` | `Unknown` |
| | `keyword_base_punned_view` | `Safe` | `Unknown` |
| | `keyword_base_anonymous_record_pointee` | `Safe` | `Unknown` |
| | `keyword_base_pointer_pointee` (`(char **)t->data`) | `Safe` | `Unknown` |
| | `keyword_base_punned_view_through_a_chain` | `Safe` | `Unknown` |
| | the other 10 cases | as tip | 5 `Safe` positive controls (qualifier, byte view, typed views to a tagged struct and to a scalar, through either spelling), 5 refusals unchanged |
| `adversarial_never_safe.json` | `place-view-punned-member-actual`, `place-view-union-pointee-member-actual` (new) | `Safe` (the base fails the suite: "SOUNDNESS REGRESSION") | `Unknown` |

The base column of the new suite was measured by running the suite's file on a
`git archive` of the base (`private/r12h/emit-base.json`, not committed). No
other lock or pin moved in the targeted suites (section 7). FL-05's own lock
is unchanged. Every move is `Safe` → `Unknown`.

## 5. Corpus movement (opt-in `current --monkey-linked`, Fluent Bit `046accf6`)

Scripts: [scripts/run.sh](scripts/run.sh) (the shared audit slot) around
[scripts/opt-in-current.sh](scripts/opt-in-current.sh) (FQ-12's, copied
unchanged: `--monkey-linked`, `SOURCE_DATE_EPOCH=1767225600`, the side tree's
user load path and `opt_in_providers.py` selection, `--jobs 12`), over the
prepared inputs `private/fb-046accf6` of the primary checkout (a git checkout
of `046accf6`). Side tree: a `git archive` of the base, whose
`providers/package.py checkers` step ran first (exit 0 both runs); the card
changes no contract, provider or profile, so the tip run used the same tree
with the tip binary. Raw reports stay in this worktree's `private/r12h/`.

| side | binary sha256 | started / finished (UTC, 2026-12-14) | exit | Safe / Pending / Unknown / Unsafe | access rows / alone / leaves | report sha256 |
|---|---|---|---:|---|---|---|
| base `7990ad584` | `015a902e…` | 09:56:08 / 10:55:51 | 0 | 1,171 / 7 / 3,605 / 21 | 2,068 / 225 / 8,700 | `5a524a42…` |
| tip `f2520b166` | `8ea90c2f…` | 11:27:18 / 12:22:06 | 0 | 1,171 / 7 / 3,605 / 21 | 2,068 / 225 / 8,700 | `0ae96f48…` |

**No row moved and no leaf changed**: 181 units and 4,804 function rows on
each side; `moved.py` reports no status move and `changed_rows.py` no row
whose status or leaf multiset differs
([evidence](evidence/)). The console dependency lines are identical (1,171
Safe rows, 567 on a declared assumption, 810 declarations consulted; 0
refuted contracts). So no Safe → Unknown row, no precision cost and no
re-attribution on this route: the prediction's "zero or a few" Safe →
Unknown rows is met at zero. The narrowing is measured only by its controls
(section 4). The `measure --declared` pinned routes were not run.

## 6. What stays open

- **`R12H-PLAIN-NAME-VIEW-AT-ACTUAL`** (registered): H-U's plain-name arm
  (`removable`) and hook H-U0 still remove a `punned-view` or an
  unclassified-pointee view of a plain name at a call actual. A scratch probe
  on the tip, `int w(struct t *t) { d_len((int *)t); return 0; }`, is `Safe`,
  though FL-05's typed reader would refuse the cast. Rule 12h's text admits it,
  so this is a divergence between two readers of one position, outside this
  card's table; not measured on the corpus.
- No item-6 remainder is registered: the measurement moved no row, so no sound
  byte read (a punned view whose callee reads through `const void *`) was
  refused on this route.

## 7. Targeted checks

| check | exit | result |
|---|---:|---|
| `gate_lean.py --module QCore.CastActualPlace --audit AuditCastActualPlace.lean` | 0 | 1 target, 1 audit (8 theorems; `propext` at most) |
| `cargo test -p qcore-c-gateway --lib` + 14 suites (cast, place, union, typed-actual, alias) | 101 → 0 | first run: lib 1,795 passed; only `typedef_alias_actual::verdict_lock_matches` drifted (the expected pin); after the re-pin, `typedef_alias_actual` 8/8, `r12h_narrow_place_view` 4/4, `adversarial_never_safe` 6/6 |
| `gateway_verdicts.py sync --suite r12h_narrow_place_view --rule 12h`, `--suite typedef_alias_actual` | 0, 0 | 15 and 18 cases |
| `cargo fmt --all -- --check`; `cargo clippy -p qcore-c-gateway --all-targets -- -D warnings` | 0, 0 | |
| LLP64 fixture scan over the changed tests | 0 | 0 counted |

Also, after the gate: `check_lean_audits.py` (lean slot) exit 0, 660
audits; `gateway_verdicts.py check --base 7990ad584` exit 0 (17 locks, 316
suites); Windows-target `cargo clippy -p qcore-c-gateway --all-targets
--target x86_64-pc-windows-msvc -- -D warnings` exit 0.

## 8. Gate

`scripts/gate_scope.py --base 7990ad584 --out private/gate` through
`private/toolchain/env.sh` on `656f51d78` (the implementation and the
report): exit 0, 8 steps passed (`private/gate/gate.json`, log
`private/gate-run.log`; a first attempt exited 1 before any step because the
output directory already existed).

| step | exit | result |
|---|---:|---|
| submodules | 0 | 1 submodule checked out |
| fmt, clippy (`--all-targets -D warnings`) | 0, 0 | |
| lean (`QCore.CastActualPlace`, `AuditCastActualPlace.lean`) | 0 | 1 audit |
| python (`unittest discover -s scripts/tests`) | 0 | 933 tests |
| rust-suite (`run_test_binaries.py`) | 0 | 771 units, 11,182 passed, 0 failed, 25 ignored |
| reevaluation_probe, reevaluation_followup | 0, 0 | |

## 9. Files likely to conflict

`docs/agents/rules/10k.md` and `12h.md` (appended paragraphs),
`docs/agents/gateway.md`, `docs/reports/INDEX.md` and `README.md`
(generated), `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`
and `tests/support/rule_entry_points.rs` (appended cases), and
`legacy_cast_semantics.rs` near `place_view_at_actual`.
