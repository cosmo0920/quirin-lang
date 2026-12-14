# FQ-13: RETENTION-FILE-SCOPE-OBJECT-ADDRESS

Card **FQ-13** (`RETENTION-FILE-SCOPE-OBJECT-ADDRESS`), base `bfdd25118`,
branch `card/fq-13-retention-file-scope-object-address`.

## Prediction (committed before implementation)

The change reads a retained actual `&G` (matched parentheses erased), `G` a
file-scope object of static (not thread) storage duration that the calling
function neither declares nor shadows, as rule 12t's static class. It only
removes `retention-undecided` refusals at such actuals; nothing is recorded
for them and no other actual is read differently.

- Pinned routes (corpus, system, slice, verdict locks): no status moves.
- Fluent Bit `src/flb_regex.c` `str_to_regex`: the `retention-undecided`
  leaves for `( & OnigEncodingUTF_8 )` and `( & OnigSyntaxRuby )` in the
  `global` holder disappear. The row stays non-Safe if another refusal stands
  (Onigmo's heap-kind releaser, rule 10h's Pending); any status move is
  attributed to this reading alone.

## Increment paragraph

See `increment_paragraph` in [integration-amendments.json](integration-amendments.json).

## What changed, file by file

- `crates/qcore-c-gateway/src/typed_access_path.rs`: the unit AST index
  keeps `static_object_declarations`, the ids of the unit's top-level
  `VarDecl`s of static storage duration (`storage_duration::storage_of`
  at file scope: storage class none, `static` or `extern`, no `tls`). It
  is carried on `StatementIndex` beside `thread_local_declarations`. The
  change is additive: no existing reader consults it.
- `crates/qcore-c-gateway/src/retention_static_object.rs` (new):
  `address_declaration(function, static_objects, thread_objects, name)`
  returns `FileScopeStatic` only when the function declares nothing named
  `name` (any `*Decl` below the root, formals included), names it at least
  once, and every `DeclRefExpr` naming it refers to a `VarDecl` id in the
  static set. Otherwise it returns `FileScopeThread`, `Local`, `NotAnObject`
  or `Unresolved`. Unit tests on synthetic AST JSON cover each class.
- `crates/qcore-c-gateway/src/retained_by.rs`: `AddressDeclaration`
  (`retained()`: `Static` for `FileScopeStatic`, `Other` otherwise);
  `static_object_address` (structural `&NAME` with matched parentheses
  erased around the whole and around `NAME`);
  `STATIC_OBJECT_DECISION_VECTORS` (19 rows) and
  `STATIC_OBJECT_SPELLING_VECTORS` (17 rows), bound by
  `static_object_vectors_bind_the_table_and_the_reading`. That test also
  checks that a static-object retention inserted anywhere in every
  `TRACE_VECTORS` path leaves the replay unchanged, and that it keys no
  removal.
- `crates/qcore-c-gateway/src/legacy_retained_by.rs`:
  `RetainedSpelling::StaticObject(String)` and
  `Parser::static_object_spelling`. The method is consulted, in both the
  parameter-holder and the path-holder retention loops, only where
  `retained_spelling` returns `None`. Every spelling the older reader
  classes (a literal, a formal, a name, a frame object, an interior) is
  therefore decided as before. `retained_class` maps it to
  `Retained::Static`, and the `global`-holder guard admits it beside
  `Literal`. Removals and the other consumers of `retained_spelling`
  (descriptor cells, the callback route, summaries) are unchanged.
- `crates/qcore-c-gateway/src/lib.rs`: the module declaration.
- `crates/qcore-c-gateway/tests/retention_static_object.rs` (new) and
  `tests/locks/retention_static_object.verdicts.lock` (new, 15 cases,
  citing rule 12t).
- `proof/QCore/RetentionStaticObject.lean`,
  `proof/AuditRetentionStaticObject.lean` (new); `proof/QCore.lean`
  (generated).
- `docs/agents/rules/12t.md` (summary and an in-place amendment);
  `docs/agents/gateway.md` and `docs/agents/README.md` (generated);
  `docs/QCORE_CONTRACT_SPEC_r0_3.md` C04.14 provenance line (Lean model and
  card added).

The change under `crates/*/src` is a semantic precision change in rule 12t.
It is not a behaviour-preserving extraction: it removes
`retention-undecided` refusals for the admitted actuals only.

## Theorems added (`QCore.RetentionStaticObject`, 13, audited)

All 13 depend on `[propext]` only. None uses `sorry` or `admit`, and none
relies on a project axiom.

- `only_a_file_scope_static_object_is_read_static`: a declaration class is
  read as static storage iff it is `fileScopeStatic`.
- `a_file_scope_static_object_outlives_every_holder`: it decides `outlives`
  in every holder.
- `a_static_object_never_records`: it never yields a record.
- `a_static_object_keys_no_removal`: its removal key names no object.
- `every_other_address_still_refuses`: every other declaration class
  decides `undecided` in every holder.
- `a_thread_local_object_in_the_global_holder_still_refuses`: the
  thread-local instance of the previous theorem, in the `global` holder.
- `a_shadowing_local_in_the_global_holder_still_refuses`: the local
  instance, in the `global` holder.
- `every_other_actual_is_decided_as_before`: any actual that is not an
  unread `&NAME` is decided by `QCore.RetentionPath.decide` unchanged.
- `the_reading_only_removes_refusals`: the new decision equals the old one,
  or the old one was `undecided`.
- `a_static_retention_is_the_identity_on_records`: a static-object
  retention leaves the records unchanged.
- `a_static_retention_never_changes_a_replay`: inserting one anywhere in a
  path leaves the replay unchanged.
- `static_object_decision_vectors_hold`: the vectors shared with Rust
  hold.
- `the_path_vectors_hold_through_the_reading`: `QCore.RetentionPath`'s
  path vectors still hold through the new table.

## Rust binding and controls

- `retained_by::tests::static_object_vectors_bind_the_table_and_the_reading`
  binds `STATIC_OBJECT_DECISION_VECTORS` to `staticObjectDecisionVectors`
  row by row, and checks the spelling vectors.
- `retention_static_object::tests::only_an_unshadowed_file_scope_static_object_is_static`
  covers the declaration reader.
- `tests/retention_static_object.rs` runs through Clang. Seven positive
  rows are Safe: an external, an internal (`( & G )`), an `extern`-declared
  (`& ( G )`) and a redeclared file-scope object in `global`, and a static
  object in a caller-supplied, a frame and a tracked holder. Eight negative
  rows are Unknown: a `_Thread_local` object, a shadowing local (before and
  after the use), a block-scope `static`, a block-scope `extern`, a
  shadowing formal and a cast each carry `retention-undecided`, and a
  member `&S.c` is refused by the access gate as before. All rows are
  pinned in the verdict lock. The LLP64 scan found 0 hazards.
- Mutation control: with `static_object_spelling` forced to `None`,
  `a_file_scope_static_object_outlives_every_holder` fails (the first
  positive row is Unknown), so the positive rows depend on the reading.
  The source was restored byte for byte and the test passed again.

## Measured verdict movement

**Pinned expectations.** One pinned row moved, and the reading alone
explains it.

| Suite | Row | Base | Tip | Attribution |
|---|---|---|---|---|
| `crates/qcore-c-gateway/tests/onigmo_user_crate_fixtures.rs` | `compile_fluent_bit` | Unknown (`retains & OnigEncodingUTF_8 in global`, `retention-undecided`) | Safe | The fixture is Fluent Bit's `onig_new(&reg, p, pe, 0, (&OnigEncodingUTF_8), (&OnigSyntaxRuby), &einfo)` over `quirin-provider-onigmo`'s contracts, with both objects declared `extern const` at file scope. Its twin `compile_frame` (`enc`, `syntax` as `0`) was already Safe. |

The row moved from `refused_and_accused_near_misses` to `admitted_shapes`,
and its two `refusal_reasons` assertions were removed (commit `cc1867a18`).
The scoped gate's first run found the move; it was the only Rust failure in
761 units. No other test, verdict lock, corpus figure or probe moved. The
docstring of `QCore.OnigmoContractPlugin.a_file_scope_address_is_refused_under_global`
now notes that these actuals are read as static. The theorem is unchanged
and still holds for `other`.

**Fluent Bit, shipped load path.** The run uses `quirin-audit current` over
`src/flb_regex.c` at Fluent Bit `1a9b0d532`
([scripts/run-current.sh](scripts/run-current.sh), FBA-1's pattern;
selection [run/selection.json](run/selection.json); the one database entry
of `private/fb-1a9b0d532/fluent-bit-clang-production/compile_commands.json`,
sha256 `fb993c5b071bae58…`). It compares a release binary built from a
`git archive` of the base (sha256 `2f1de192fab1d753…`) with one built from
this branch (`ef1930b2bdcb8aa6…`). On the base, `str_to_regex` is Unknown
with `call to uncontracted function onig_new`: the shipped load path does
not read `quirin-provider-onigmo` (a user-load-path crate, rule 53; see
ONIGMO-PROVIDER-PLUGIN §1). The retention is therefore never consulted on
that route, and no move is predicted there.

Both sides exited 0 ([run/moved-rows.json](run/moved-rows.json)). The unit is Unknown on both, with 24 unsupported operations and 12 unresolved aliases. Its 13 function rows are 2 Safe and 11 Unknown on both sides, and no row changed its status or leaves. `str_to_regex` keeps `call to uncontracted function onig_new`, which matches the prediction for the shipped route. The report digests differ only in the build and evidence identities. Raw outputs are in `private/measure/run-{base,change}/`.

**Fluent Bit, opt-in (user load path).** Not run. ONIGMO-PROVIDER-PLUGIN's
`evidence/callers.sh` needs the installed checker packages and the
generated user load path. On that route `compile_fluent_bit` predicts that
`str_to_regex`'s `onig_new` call no longer refuses `retention-undecided`.
The row's other leaves (`check_option`, `pattern`, `new_end`) keep it
Unknown. Running `quirin-audit measure --declared` on that route is left
to the integrator.

## What stays open

- `RETENTION-FILE-SCOPE-OBJECT-ADDRESS` is discharged and retired in
  [integration-amendments.json](integration-amendments.json).
- A block-scope `static` object also has static storage duration. It is not
  read here, which is the refusing direction. No follow-up is registered:
  no measured caller needs it.

## Findings

1. `ONIGMO-OUT-SLOT-HOLDER` names `RETENTION-FILE-SCOPE-OBJECT-ADDRESS` as
   one way to discharge it ("either an out-slot holder ..., or
   RETENTION-FILE-SCOPE-OBJECT-ADDRESS"). This card does not edit that
   entry, because it is another queue row. Its Fluent Bit premise
   (`str_to_regex` refused `retention-undecided`) no longer holds once this
   card lands, as `compile_fluent_bit` shows. The integrator or that row's
   card can retire it against this report.
2. The scoped gate's first Python run failed on two items, both fixed on
   the branch. The new suite was not enrolled in a gateway verdict lock, so
   `locks/retention_static_object.verdicts.lock` was added (15 cases,
   `rule_citation` 12t). `docs/reports/INDEX.md` was stale and has been
   regenerated.

## Files likely to conflict

- `crates/qcore-c-gateway/src/legacy_retained_by.rs`,
  `crates/qcore-c-gateway/src/retained_by.rs`: other rule 12t cards.
- `crates/qcore-c-gateway/src/typed_access_path.rs`: a field added to the
  unit index and to `StatementIndex`.
- `crates/qcore-c-gateway/src/lib.rs`: one module line.
- `crates/qcore-c-gateway/tests/onigmo_user_crate_fixtures.rs`: Onigmo
  cards, for example `ONIGMO-OUT-SLOT-HOLDER` and
  `OWNED-NULLABLE-NULL-CONSTANT-ACTUAL`.
- `docs/agents/rules/12t.md` and the generated `docs/agents/gateway.md`,
  `docs/agents/README.md`, `proof/QCore.lean`, `docs/reports/INDEX.md`.
- `docs/QCORE_CONTRACT_SPEC_r0_3.md` (the C04.14 provenance line).

## Gate table

All runs use `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base bfdd25118 --out <dir>`, never `--full` or `--landing`. Logs are in
the worktree's `private/`. The second run's `gate.json` is copied to
[gate.json](gate.json).

| Run | Tip | submodules | fmt | clippy | lean | python | rust-suite | probes |
|---|---|---|---|---|---|---|---|---|
| 1 (`private/gate/`) | `e78a79e08` | 0 | 0 | 0 | 0 (654 audits) | 1 (922 tests, 4 failures: unenrolled new suite ×3, stale INDEX) | 101 (761 units, 11079 passed, 2 failed: `onigmo_user_crate_fixtures`, the pinned move) | 0, 0 |
| 2 (`private/gate2/`) | `c974e071e` | 0 | 0 | 0 | 0 (654 audits) | 0 (922 tests, 0 skipped) | 101 (761 units, 11077 passed, 4 failed in `qcore-audit`, see below) | 0, 0 |
| `qcore-audit` rerun (`private/rerun-audit/`) | `90b1965b8` | | | | | | not run: stopped in the queue (four suites ahead, about 3 h each) | |

Run 1's failures are fixed on the branch: the suite was enrolled in a lock
(`43c7aa5a9`), the row re-pinned (`cc1867a18`), and the index regenerated.
All four of run 2's failures (`member_prepass_routes`, `outer_projection`,
`no_build_cli`, `cycle19_current_command`) came from a commit made during the
run. This card committed `90b1965b8` at 08:57:05 while those binaries ran.
The analyser stamps `HEAD` into every report's `evidence_version`, so two
runs of one test straddled two heads. The decoded diffs differ only in
`contract-hypothesis-graph.v1:c974e071e…` versus `…:90b1965b8…`, and one
test lost its freshly relinked `quirin-audit` dylib at the same moment. The
same four tests passed in run 1. A rerun of `qcore-audit` alone under
`gate_slot.py rust-suite` was queued with `HEAD` held still. This card
stopped it while still queued, with four rust-suites ahead, so **the scoped
gate has no clean run on the final tip**. The integrator's full gate on the
merged tip is the next run of those four tests.

Other checks:

| Command | Exit | Result |
|---|---|---|
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 654 Lean audits passed |
| `gate_slot.py lean -- python3 scripts/gate_lean.py --module QCore.RetentionStaticObject --audit AuditRetentionStaticObject.lean` | 0 | 13 theorems, `[propext]` only |
| `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | |
| LLP64 fixture scan over the card's test diff | 0 | 0 counted, 0 found |
| `python3 scripts/gateway_verdicts.py check --base bfdd25118` | 0 | 7 locks, 310 suites |
| `apply_amendments.py integration-amendments.json --check`, `check_report_hygiene.py` | 0, 0 | |
| measurement runs (base, change) | 0, 0 | see Measured verdict movement |
