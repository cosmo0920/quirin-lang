# FQ-78: W47-PUBLICATION-NESTED-STORE-READER

This card covers matrix follow-up `W47-PUBLICATION-NESTED-STORE-READER`,
registered by W47-LEXICAL-CLOSURE-NESTED-ASSIGNMENT and triaged by FT-2
(Batch Q, effort S, area gateway). USER DIRECTION 2026-12-13: one card per
remaining named follow-up. Base `892c0d37b`. Gateway rule **10** (amended),
Lean module `QCore.PublicationNestedStoreReader`. A reader-completeness card
in the fail-closed direction: no verdict head moves.

## Increment

**FQ-78 (gateway rule 10 amended).** The continued-access publication record
(`publication::indirect_publications`, card CTWIN-RESIDUALS) names a store
into an object that outlives the call (`g.f = h`, `g->f = h`, `g[i] = h`). It
read such a store only from a statement that *starts* with its destination,
at the statement's first top-level `=`. The reader now keeps that reading and
also reads every continued-access store of the body through rule 10o's token
reader, `lexical_nested_assignment::member_stores`, wherever the store
stands:

- nested in a condition, a loop header or a `for` clause;
- in a comma or `?:` operand, or later in its statement;
- in the body of an unbraced `if`, `else` or `do`, or after a label;
- through a `*g` dereference or a parenthesised base `(g).f`.

A modeled base (the leading name, or the one name of a parenthesised base)
decides by itself: a destination publishes, a local aggregate does not. A base
the reader cannot model (a cast `((T *)g)->f`, a call's result `f(g)->f`, a
parenthesised dereference `(*g).f`) is **refused, not admitted**: it is read as
a publication into the first destination its spelling names outside a member
position. A record is keyed at its statement's line and at its destination's
own line. Records on one line keep the union of their sources; the old
`insert` kept only the last.

The record acts only at a statement that is already refused (the
`LegacyInstruction::Unknown` arm of `legacy_transfer`). There it names the
publication, marks the stored identities' effect unresolved and poisons the
bindings. It never certifies. In the controls no verdict head moves: the
statements the old reader missed were already refused, and card
W44-LEAK-PIN-AUDIT's refused-escape rule had already withdrawn their residual
`leak`. What moves is the diagnostic vector: 27 of 31 control outcomes now
name the publication, and the released ones also carry the poisoning's
`unknown_alias:h` or nullable refusal.

## 1. Re-verification at base

At `892c0d37b` the reader is unchanged since CTWIN-RESIDUALS:
`read_indirect_store` takes `statement.first()` as the place and
`simple_assignment` (first top-level `=`). Rule 10o's
`lexical_nested_assignment::destination` explicitly names no member store, so
no rule-10o consumer read these stores either. The entry has no `depends_on`.

A probe at base ([base outcomes](artifacts/base-outcomes.txt)) confirmed the
gap and the follow-up's direction. Every nested, unbraced, parenthesised and
cast spelling lacked the `publication:` key the statement-first spelling
carries. None was `Safe`, released or not: each statement was refused by the
indirect-access gate, a branch or loop condition refusal, or the
formal-mutation refusal. The only `leak` claims were real: `if (n) g.slot = h;`
with no release leaks `h` on the `n == 0` path.

## 2. What changed, file by file

- `crates/qcore-c-gateway/src/lexical_nested_assignment.rs` (a hook block
  before the tests): `MemberStore`, `member_stores`, and the backward
  destination reader `continued_destination`. It reads a postfix expression
  (`.`, `->`, `[ ]`, a call's argument list) back to its primary (a name or a
  group), then the unary `*` run before it. A `*` run counts as a dereference
  only after a statement or operand boundary, so declarators (`struct t *p = …`,
  `char *p = …`) are no store. A group after a control header (`if (n) (g).f`)
  is not read as a call. The value is an `Assignment`'s (`value_end`). Unit
  test: `every_continued_access_store_is_read_wherever_it_stands`.
- `crates/qcore-c-gateway/src/publication.rs`: `indirect_publications` records
  each statement run, then adds every `member_stores` record through
  `read_member_store`; `merge_publication` replaces the overwriting `insert`.
  The statement reading itself is unchanged.
- `crates/qcore-c-gateway/tests/unit/publication.rs`: five unit tests (every
  nested spelling; unmodeled bases refused, local bases and member-position
  names not; declarators, designated initialisers, compound assignments,
  comparisons and variable destinations no store; line keys and the source
  union; every statement record kept) and the vector binding
  `publication_nested_store_reader_vectors_hold`.
- `crates/qcore-c-gateway/tests/fq78_publication_nested_store_reader.rs`: six
  Clang-backed control tests, 31 outcomes (below), and `verdict_lock_matches`,
  which pins all 31 bodies in the new lock
  `tests/locks/fq78_publication_nested_store_reader.verdicts.lock`
  (`gateway_verdicts.py sync`: 27 Unknown, 4 Unsafe, 0 Safe).
- `crates/qcore-c-gateway/tests/vectors/publication_nested_store_reader.vectors.json`
  (44 rows) and the generated `proof/QCore/Vectors/PublicationNestedStoreReaderVectors.lean`.
- `proof/QCore/PublicationNestedStoreReader.lean`,
  `proof/AuditPublicationNestedStoreReader.lean`; `proof/QCore.lean`
  regenerated.
- `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`: case
  `unbraced-nested-publication-then-release`;
  `tests/support/rule_entry_points.rs`: rule `10` entry
  `publication::indirect_publications`.
- `docs/agents/rules/10.md` (amendment paragraph), `docs/agents/gateway.md`
  regenerated.

No other `crates/*/src` file changes. `legacy_transfer`'s consumer is
untouched.

## 3. Lean

`QCore.PublicationNestedStoreReader` imports `QCore.PublicationCustody` and
models a store as its position (statement-first or nested), whether it starts
its statement with its base name, and its base (modeled name, or an unmodeled
spelling's names). Theorems, all audited (`AuditPublicationNestedStoreReader.lean`,
14 `#print axioms`, only `propext` and core axioms):

- `the_amended_reading_keeps_every_statement_record`: monotone over the old
  reading;
- `the_nested_reading_covers_the_statement_reading`: the kept reading is
  redundant, kept by construction;
- `the_statement_reading_misses_a_nested_store`,
  `the_statement_reading_misses_a_parenthesised_base`: the gap, witnessed;
- `a_modeled_base_is_read_exactly_when_it_outlives`: a local aggregate
  publishes nothing;
- `an_unmodeled_base_naming_a_destination_is_refused`: refused, not admitted;
- `the_place_read_outlives_the_call`;
- `an_unmodeled_base_naming_no_destination_is_not_read`: the stated residual,
  as `CTWIN-PUBLISH-INDIRECT-POINTER`;
- `the_nested_record_never_certifies` (reusing
  `the_indirect_record_never_certifies`) and
  `a_read_store_withdraws_a_published_leak`;
- `merged_records_keep_every_source`;
- `the_amended_reader_both_reads_and_declines` (non-vacuity);
- the generated `nested_store_read_vectors_hold` and `_count` (44 rows).

Faithful token extraction (which shape a spelling is, which names stand
outside a member position) and the Rust-to-Lean correspondence are review
premises (constraint 28). The vector table is driven through
`indirect_publications` itself.

## 4. Controls (base and tip)

`fq78_publication_nested_store_reader` prints every outcome as an `OUTCOME`
line. The base column was measured by building a `git archive` of
`892c0d37b` in the card's private scratch space with the same test, its
assertions disabled ([base](artifacts/base-outcomes.txt),
[tip](artifacts/tip-outcomes.txt)). A `git archive` of `fa88eb594` (the
branch's parent commit, without this card's change) gives the same 31
outcomes.

| Control | Base | Tip |
|---|---|---|
| unbraced `if`/`else` both arms publish (3 spellings, one multi-line) | Unknown, no publication | Unknown, publication named |
| condition, loop header, comma, `?:`, value, parenthesised, cast, label, `do` (10 spellings × released/unreleased) | Unknown, no publication | Unknown, publication named, no `leak` |
| one-armed unbraced publication (3 spellings) | Unsafe, `leak` (real: the other arm) | Unsafe, `leak`, publication named |
| unbraced store into a local aggregate (2) | Unsafe `leak` / Unknown | unchanged |
| statement-first store (2) | Unknown, publication named | unchanged |
| released `if`/`else` both arms | Unknown | Unknown, publication, `unknown_alias:h`, nullable refusal |

No outcome is `Safe` at either point, and no verdict head moves.

## 5. What stays open

- The pinned corpus census behind the follow-up's 3,649 records was not
  re-run: its inputs (`qcore-c/build/cycle19`) are absent on the card host.
  The system slice had 0 such records. The re-pin is measured by the scoped
  gate's Rust suite (see [gate.md](gate.md)).
- A `*g = h` store at statement start is classified as an unsanctioned store,
  not a `LegacyInstruction::Unknown`, so its new record is never consulted.
  That statement is already refused and poisons every binding, and no control
  showed a residual claim there. No follow-up.

## 6. Findings

- **`FQ78-SCALAR-FLAG-LOOP-REPLAY-ASSERT`** (registered). The card branch was
  created on `origin/main`'s `bf3bc6e91` and `fa88eb594` (gateway transfer
  fixes above `892c0d37b`, not this card's work). At `fa88eb594`, with no
  change of this card, six gateway tests fail in a debug build at
  `legacy_joined_leak_witness::settle`'s
  `debug_assert!(replay.fixed_point(None) == settled, …)`:
  `contextual_recursion` (2), `handoff_direct_call` (1),
  `nullable_lazy_constructor` (1), `parenthesised_callee` (1) and
  `relational_postconditions` (1); the scoped gate's suite adds
  `qcore-audit`'s `no_build_cli::the_call_boundary_acceptance_fixtures_read_as_recorded`
  (the same assertion), which also fails at `fa88eb594` without this card's
  change. The first four binaries pass at
  `892c0d37b` and at `bf3bc6e91`, so `fa88eb594` ("track nonzero scalar-flag
  correlation across loops and break") introduced the divergence.
  `relational_postconditions` was not re-run at those two points. A
  for-clause store `for (loc.slot = h; n > 0; n--)` after an acquisition is
  Unknown at `892c0d37b` and `bf3bc6e91` and panics at `fa88eb594`, local or
  file-scope aggregate alike. A release build skips the assertion, so rule
  84's leak settlement then reads a replay that does not reproduce the work
  list. The same six tests fail with this card's change and without it
  (identical failure lists), so the scoped gate's Rust suite inherits all
  seven.
- The 31 control outcomes are identical at `892c0d37b` and at `fa88eb594`
  without this card's change, so the base column holds for both.

## 7. Files likely to conflict

`crates/qcore-c-gateway/src/lexical_nested_assignment.rs` (FQ-75 adds
`parenthesised_names` after `written_names`; this card's block sits before the
tests module, and both add a unit test), `tests/fixtures/adversarial_never_safe.json`
and `tests/support/rule_entry_points.rs` (both append at the end, as FQ-75
does), `proof/QCore.lean`, `docs/agents/gateway.md`, `docs/reports/INDEX.md`.

## 8. Gate

See [gate.md](gate.md).
