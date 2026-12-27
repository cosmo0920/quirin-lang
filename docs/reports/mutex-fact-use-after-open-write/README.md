# MUTEX-FACT-USE-AFTER-OPEN-WRITE: a fact ends at the write that overwrites its data

Row R03. Base `906a40933`, rule at `396d05be4`.

**Increment.** `assert f with g; open g; write p with g; use f; close g;` was
accepted: a write ended an overlapping fact at the `close`, not at the write. It
is refused now (`Q616`), in the Rust checker, in `compile_files` and in the Lean
model. No emitted program changes.

## The rule

| Event | Facts of the guard that end |
|---|---|
| `write p with g` | those whose footprint the write overlaps, at the write |
| `grow` | those overlapping the interval it adds |
| `close g` | those overlapping a write made in the region |
| `unlock` | all, as before |

A fact about another payload of the same mutex stays usable.

**`assert` between the write and the `close`.** The fact describes the new data,
so it is usable until the next overlapping write or the `close`. The `close` still
ends it. That was refused before, and the card turns no refusal into an
acceptance: the fact was asserted while the invariant was open, and a section that
relies on it afterwards asserts it again.

Spec L16.3 states this, and so does grammar page G02c.

## Lean

- `accessEffect` clears the guard's facts at a write and `growProtectionEffect`
  at a growth. `no_fact_is_used_after_a_write` and `a_read_keeps_the_facts` are
  new and audited; `grow_marks_the_section_it_ran_under` says more.
- The model's guard record has no fact footprints, so there a write ends every
  fact of the guard. It refuses more than the checker where a write reaches part
  of what the mutex protects. In the flat fragment of `QCore.SourceMutexTrace` a
  mutex guards one payload, and there the two agree on every vector.
- Every theorem of `SourceMutexTrace` and `TaskMutexAdmission` is kept.
- `compiler/tests/ct_mutex_guard_proof_leg.rs` transcribes the model's step. Its
  `close` had been out of date since the wider-fragment card and is corrected.

## Vectors and tests

`source_mutex_trace.vectors.json` holds 994 programs (989 before): five named rows
are new, for a fact asserted again after a write, used after a second write, used
between the open and the write, not asserted again beside one that is, and about
another payload. The generator is random, so seven other rows hold a new program.

Tests: three in `mutex_invariant::tests`, two in `source_mutex.rs`, and the vector
comparison.

## Census

| Compared at base and at the rule | Inputs | Moved |
|---|---:|---|
| the 989 old vectors | 989 | 3, accepted to `Q616` |
| tracked `.qr`, `.qv`, `.qcore`, `.qc`, `.qrlib`: parse, compile without and with a 64-bit target | 1,446 | 0 |
| tracked `.qr`, `quirin emit`, bytes | 516 | 0 |
| every text the base Rust suite gives the parser | 81,285 | 4 |

The three vectors are `accepted_38`, `edited_37` and
`fact_used_after_a_write_in_the_open_region`; each uses a fact after an
overlapping write in one open region. The four texts are those three and one
edited form of `accepted_38` that was refused already and now names two more
stale uses. No refusal became an acceptance and no emitted C changed. The census
ran with the held rule below in the tree; its moves carry `Q000`, these `Q616`.
Measured once, the driver is not shipped.

## Mutations

`scripts/mutations.py`, log `mutations.log`: eight mutants, four of the
Rust checker and four of the Lean definitions, are all caught, and both baselines
are green afterwards. Taking the growth's call out of the Rust checker is not among
them: a growth adds bytes no earlier fact covers, so that call ends no fact today.

## Held: FUNCTION-NAME-TAIL-IS-DISCARDED (row R07)

The rule is written, tested and **not in the tip**: `9dbda6156` and `29a0149ff`,
taken back by `73e825adf`. The token after a declared name must open the rest of
the declaration, and anything else is refused at its own span (`Q000`).

One pinned source relies on the skip. `GOLDEN` in
`crates/qcore-frontend/tests/unit/frontend.rs` declares

```text
fn work[file_count: Idx<Count<File>>](file: own<File> use one, flag: bool) -> …
```

The parser drops the bracket: no route reads the binder, and neither the spec nor
the grammar page has the form. With the rule
`parses_complete_golden_surface_and_preserves_exact_text` and
`classifies_all_sequential_statement_families` fail. The brief says to stop there.
To finish: decide the golden, then revert `73e825adf`.

- **Drop the binder from the golden** (recommended): the rule lands as written.
- **Keep the form**: the grammar needs a declared binder list that is read, which
  is a new card.

No tracked source or contract relies on the skip: in 1,446 files each function,
error, resource, `type`, `const` and scope name is followed by its opener. Of the
81,285 texts, seven move under this rule. One was compiled and is refused: the
hidden-name probe `fn main#closure1()` of `closures.rs`, whose test accepts
either. The others were refused by the compiler already: the golden above
(`Q038`), `fn main<T>(` and `fn painter<T>(` in `task_mutex_route.rs` (`Q600`),
two `p<T>` contracts (`Q401` as sources; their contract check refuses them), and
`const x = 1;`, whose `Q000` now stands at the `=`. HEAD_eight mutants, four of the
Rust checker and four of the Lean definitions, are all caught, and both baselines
are green afterwards. Taking the growth's call out of the Rust checker is not among
them: a growth adds bytes no earlier fact covers, so that call ends no fact today.

## Registered

`SOURCE-DECLARATION-BODY-TOKENS-UNREAD`: stray tokens inside a declaration or
before an `if` condition are dropped too. Not the same defect, not fixed.

## Proposed row text (not applied)

R03, `remaining_boundary`: "compared with the Lean lowering on 989 vectors"
becomes "on 994 vectors". `support.mechanized`: "120 audited declarations" becomes
122. R07 has no change until the held rule lands. `full_conformance` stays false.

## Files likely to conflict

`docs/reports/INDEX.md` and `docs/reports/README.md` (generated); the vector JSON
and its Lean module (generated).
