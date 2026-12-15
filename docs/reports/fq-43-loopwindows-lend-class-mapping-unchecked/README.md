# FQ-43: LOOPWINDOWS-LEND-CLASS-MAPPING-UNCHECKED

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `24d4db098`, branch `card/fq-43-loopwindows-lend-class-mapping-unchecked`.
Follow-up `LOOPWINDOWS-LEND-CLASS-MAPPING-UNCHECKED` (source
[stability-reeval-5](../archive/language-and-tooling/stability-reeval-5/README.md)
§3.3; triage [FT-2](../ft-2-followup-triage/README.md) Batch J, effort S, area
proof, no `depends_on`).

## Increment paragraph

**FQ-43 LOOPWINDOWS-LEND-CLASS-MAPPING-UNCHECKED** (2026-12-15; base
`24d4db098`). The collapse of the Rust `BufferEvent` constructors into
`QCore.LoopWindows.LendEvent`'s three classes is no longer a doc comment. It is
now the Lean table `constructorClasses`, with 23 rows. There is one row per
constructor. `Convert`, `Compute` and `FieldWrite` get an operand-shape suffix,
because their class depends on whether the operand is a binding. Four audited
theorems decide the table on the Lean side, with no project axioms.
`compiler/tests/composed_window_reach.rs` reads that table as text and fails
on any mismatch:

- every variant of the Rust `BufferEvent` declaration must have a row, and
  every row must name a variant;
- one event of each shape, built naming the loan, must be classified by
  `last_uses` and `window_unnameable_events` as its row says;
- every shared agreement row is now replayed with its leaves spelled by every
  constructor of the matching class, so `Lend`, `Load`, `Extent` and `Release`
  are each leaves of the shared grammar.

The comment had gone stale: it counted 16 constructors, and the enum has 20.
The check found no class mismatch, so no compiler behaviour, verdict, lock or
pinned expectation moves. Five uncommitted mutations each turn the test red.
The follow-up is retired.

## 1. Check before building

At base `24d4db098` the follow-up was open in
`docs/reviews/r0_3/acceptance_matrix.json` `named_followups` with the triage's
text. `git log --oneline 24d4db098 --grep LOOPWINDOWS-LEND-CLASS-MAPPING-UNCHECKED`
returns nothing. The measurement still held:

- the agreement test's `parse` built only `Store`, `FieldStore`, `Bind` and
  `Repeat`;
- `LendEvent`'s doc comment stated the mapping in prose, as "16 constructors,
  five `names`, four `fieldPath`, six `quiet`".

The follow-up text was also stale in a way that strengthens it. Since it was
written, `BufferEvent` has grown `Convert`, `Compute`, `FieldWrite` and
`CopyBind`, for 20 variants in all. Three of those are shape-dependent in
`custody_names_at_any_depth`, so the prose mapping no longer even counted the
constructors.

## 2. What changed, file by file

This card uses both discharge options together. The mapping is a single-source
table that both sides read, and the shared grammar spells a leaf with every
constructor of every class.

- `proof/QCore/LoopWindows.lean`:
  - `LendEvent`'s doc comment no longer states the mapping. It points to the
    table, and the stale "sixteen" in §8 is corrected.
  - New §9 subsection: `ConstructorRow`, `constructorClasses`, `leafOf`,
    `tableConstructors`, `classOf`, `constructorTableHolds` and four theorems.
    No existing definition or theorem changed.
- `proof/AuditLoopWindows.lean`: `#print axioms` for the 9 new declarations.
- `compiler/tests/composed_window_reach.rs` (test only):
  - The grammar parser is now a module-level `parse_with(spelling, named,
    quiet, field)`, which builds each leaf with the constructor the caller
    names. The original test's `parse` is `parse_with(_, "Store", "Bind",
    "FieldStore")`, so its existing assertions are unchanged.
  - New helpers:
    - `class_rows`, which reads the Lean table;
    - `buffer_event_variants`, which reads the variant names from the
      `pub enum BufferEvent` declaration in `std_buffer.rs`;
    - `shape_key`, an exhaustive match with no wildcard, so a new variant is a
      compile error here;
    - `sample`, which builds one event per table key and puts the given name
      at every name position the constructor has;
    - `observed_leaf`, which classifies an event through the public
      `last_uses` and `window_unnameable_events`.
  - New test `the_lean_class_table_binds_every_buffer_event_constructor`.
  - The agreement test now also replays all 8 shared rows under every
    combination of class constructors: 9 named × 9 quiet × 4 field-path
    shapes, for 2,592 replays.
- `docs/reports/fq-43-loopwindows-lend-class-mapping-unchecked/`: this report,
  `integration-amendments.json`, `mutations.py` (the harness) and
  `mutations.log`.

There are no changes under `crates/*/src` or `compiler/src`.

## 3. Theorems added (`QCore.LoopWindows`)

| Theorem | States |
| --- | --- |
| `the_constructor_table_holds` | Each row's leaf is the rendering of the class it declares (`leafOf`), and each of the classes `l`, `f` and `q` has at least one constructor. |
| `the_constructor_table_names_each_constructor_once` | `tableConstructors` is `Nodup`, so no constructor has two stated classes. |
| `the_custody_constructors_name_the_loan` | `Store`, `Load`, `Extent`, `Release` and `Lend` each have the class `names "l"`. |
| `the_field_path_constructors_are_exactly_the_four` | The rows with class `fieldPath` are exactly `FieldStore`, `FieldLoad`, `FieldExtent` and `FieldRelease`. With `the_unnameable_events_are_exactly_the_inadmissible_ones`, these are the constructors a loop body may not hold. |

All are proved by `decide`. The audit reports "does not depend on any axioms"
for all 9 new declarations.

## 4. The Rust binding and its controls

`the_lean_class_table_binds_every_buffer_event_constructor` fails if any of
these holds:

- a `BufferEvent` variant has no row;
- a row names a variant that does not exist (a stale row), or a row repeats;
- a row's sample, built naming `l`, is classified differently from the row by
  the Rust window functions;
- a sample built naming `z` names `l`;
- `Repeat` does not behave as a loop: an empty body must name nothing, and a
  body naming `l` must name `l`.

`sample` asserts `shape_key(sample(k)) == k`, so a builder cannot drift from
its key. `shape_key` has no wildcard, so a new variant fails compilation until
it gets a key and therefore a row.

**Mutation controls.** The harness is `mutations.py` and its output is
`mutations.log`. Each mutation was applied by rewriting bytes, the targeted
test was run, and the original bytes were restored and the round trip
asserted. None was committed.

| Id | Mutation | Result |
| --- | --- | --- |
| M1 | Lean table: `Lend`'s leaf `l` changed to `q` | killed (class test) |
| M2 | Lean table: `CopyBind` row removed | killed (coverage) |
| M3 | Lean table: stale `Gone` row added | killed (class test and replay) |
| M4 | Rust `custody_names_at_any_depth`: `Lend` moved to the quiet arm | killed (class test and replay) |
| M5 | Rust `custody_names_at_any_depth`: `Extent` moved to the quiet arm | killed (class test and replay) |

The baseline after restoring was green (exit 0). By construction, the
pre-card agreement test could not see M4 or M5, because it built only
`Store`; this was not measured separately. On the Lean side, editing a row's
leaf without its `event` (or the reverse) fails `the_constructor_table_holds`
at build.

## 5. What stays open, and findings

Nothing in this follow-up stays open.

**Finding (agreement, no action).** `Line` and `Construct` are `quiet` in both
models, even when built naming the loan:

- `Line`: a `print` of a loan name is refused by the value half, and
  `borrow NAME` refuses on this route (`line_operand`, `CrossesBoundary`).
- `Construct`: an owned field beside a lend is refused before any window is
  computed (`OWNED-FIELD-LEND-WINDOW`).

The table now pins both facts, so a change to either fails the test. This adds
no new trust boundary; it is the one `custody_names_at_any_depth`'s comments
already state.

**Boundary.** This binds the class mapping and the window function's per-event
classification. It does not prove a Rust-to-Lean refinement (constraint 28).
The successor `LOOPWINDOWS-BINDING-IS-FINITE` remains as recorded.

## 6. Files likely to conflict

- `proof/QCore/LoopWindows.lean` (§8 doc, and the end of §9);
- `proof/AuditLoopWindows.lean` (append);
- `compiler/tests/composed_window_reach.rs` (§5);
- the generated `docs/reports/INDEX.md`.

## 7. Gates

| Command | Exit | Notes |
| --- | --- | --- |
| `gate_slot.py lean -- gate_lean.py --module QCore.LoopWindows --audit AuditLoopWindows.lean` | 0 | 1 target built, 1 audit passed |
| `gate_slot.py build -- cargo test -p qcore-compiler --test composed_window_reach` | 0 | 13 passed, 0 failed |
| `mutations.py` | 0 | 5/5 killed; baseline exit 0 |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy -p qcore-compiler --test composed_window_reach -- -D warnings` | 0 | |
| Windows target: the same clippy with `--target x86_64-pc-windows-msvc` | 0 | `CARGO_TARGET_DIR=private/win-target` |
| `gate_slot.py lean -- check_lean_audits.py` | 0 | 668 Lean audits passed |
| `scripts/gate_scope.py --base 24d4db098` (scoped, at `15a20c816`) | 143 (stopped) | See below |

The scoped gate was stopped by this card. These steps passed:

- `submodules`;
- `fmt` (0);
- `clippy-qcore-audit` (0);
- `clippy-qcore-compiler` (0);
- `lean` (0: 1 module, 1 audit);
- `python` (933 tests, OK).

Its `rust-suite` step waited 58 minutes in the shared audit/rust-suite queue
without starting, behind a full landing suite. Per the brief, the gate was
stopped (exit 143). The step's four planned targets were run directly in the
build slot on the same tree, and all passed (exit 0):

- `qcore-compiler::test::composed_window_reach` (13 passed);
- `proof_leg_digests` (3 passed);
- `float_ieee_vectors` (3 passed);
- `qcore-audit::test::rule_switch_entry_points` (4 passed).

The supervisor runs the Rust suite on the merged tip.

Logs are private, under `private/gate-slot/` and `private/fq43-mutations/` in
the worktree.
