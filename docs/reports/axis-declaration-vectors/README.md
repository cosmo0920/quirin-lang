# AXIS-DECLARATION-VECTORS: axis declaration checking on every short list

Row R05, first of two cards. The second is
[AXIS-DECLARATION-GRAMMAR](../axis-declaration-grammar/README.md). Base `93f777dc8`.

**Increment.** `StaticEnvironment::check_all` was tied to the Lean function
`SourceValidation.collectErrors` by example rows. It is now compared with it on
every declaration list of at most four declarations: error kinds, positions and
order, and the accepted environment. Lean proves that the shared rows cover all
those lists. No compiler source, verdict, lock or existing generated module
changed. Rust and Lean agree on every list.

## The bound

Four declarations is the smallest bound that holds all three error kinds at
once: two dimensions of one name and two axes of one name, one of them over an
undeclared dimension. The family therefore has duplicates of both kinds, unknown,
forward and backward references, and named and `Count` axes together.

What it leaves out:

- lists of five or more declarations, for example two separate duplicate pairs
  of each kind;
- on the Rust side, spellings other than the two used. On the Lean side names do
  not matter, and that is proved.

## The vectors

`axis_declaration_cases.vectors.json` has 2,122 rows, 136 accepted and 1,986
rejected. A row numbers its names: dimension names and axis names separately, in
order of first use. `QCore.AxisDeclarationCases.code` is the stated encoding:
dimension `d` is the string `D`*d*, axis `x` is `X`*x*, and a `Count` nominal is
`N`. Lean evaluates `collectErrors` itself on those strings. The lists are nested
`cons`/`nil` constructors, so the generator did not change.

## What was proved

| Theorem | Statement |
| --- | --- |
| `collectErrors_rename` | Renaming dimension names and axis names, each injectively on the names that occur, renames the errors and changes nothing else. A dimension name and an axis name may become equal. |
| `collectErrors_blank` | `Count` nominals never affect the errors. |
| `every_short_list_is_a_case` | Every list of at most four declarations is one case of the family `cases 4` with its own names put back, `Count` nominals aside, and so are its errors. |
| `rows_are_the_cases` | The rows of the vector file are exactly `cases 4`. |
| `every_short_list_is_a_row` | So the errors of every such list are one row's expected value with the names put back. |

These are theorems about the Lean function.

## How it is bound to Rust

`compiler/tests/axis_declaration_vectors.rs` does not rely on the renaming
theorem for Rust.

- `check_all_matches_lean_on_every_short_declaration_list` runs `check_all` and
  `check_located` on 102,038 lists: every way the dimension, axis and nominal
  names of a list can coincide, so self references are included. Each runs under
  two spellings with opposite sort order, with all four axis modes in use. 5,383
  lists are accepted, and then the environment must hold every declaration.
- `source_diagnostics_name_the_declaration_lean_names` writes each of the 2,122
  rows as source text with a function before each declaration. Every expected
  error must be one `Q016` with the expected message, whose span is exactly that
  declaration's text. 6,133 errors were compared.

This is a comparison on a finite family, not a proof about the Rust code.

### Mutations

`scripts/mutations.py` covers both cards. It applies one change at a time,
restores the bytes and ends with green baselines. The log is
[mutations.log](mutations.log).

| Mutation | What failed |
| --- | --- |
| `first_loop_reports_the_index_before` | 3154 of 204076 runs differ from Lean |
| `first_loop_stops_at_one_error` | 122 of 204076 runs differ from Lean |
| `second_loop_reports_the_duplicate_first` | 77272 of 204076 runs differ from Lean |
| `second_loop_forgets_an_invalid_axis` | 108632 of 204076 runs differ from Lean |
| `second_loop_refuses_forward_references` | 11116 of 204076 runs differ from Lean |
| `second_loop_reads_the_count_nominal` | 175580 of 204076 runs differ from Lean |
| `second_loop_mixes_the_two_namespaces` | 37560 of 204076 runs differ from Lean |
| `frontend_attributes_to_the_next_slice` | 1986 of 2122 sources differ from Lean |
| `parser_accepts_any_word_for_ordered` | 78 of 9057 runs differ from Lean |
| `parser_swaps_total_and_peak` | 390 of 9057 runs differ from Lean |
| `parser_reads_count_as_a_name` | 159 of 9057 runs differ from Lean |
| `parser_reserves_its_own_words` | 57 of 9057 runs differ from Lean |
| `frontend_forgets_the_separator` | 2865 of 3885 runs differ from Lean |
| `frontend_maps_to_the_last_slice` | 2865 of 3885 runs differ from Lean |
| `lean_first_loop_forgets_names` | 25 vector theorems false |
| `lean_second_loop_keeps_the_index` | 35 vector theorems false |
| `lean_axis_errors_come_first` | 22 vector theorems false |
| `lean_mode_without_the_dot` | 24 vector theorems false |
| `lean_count_is_a_plain_name` | 20 vector theorems false |

All 19 were caught. An earlier form of the slice test had one declaration in most rows
and let two mutants of the slice buffer through; each row now stands between two
other dimension declarations.

## Proposed row text (not applied)

R05, `support.mechanized.note`, replacing "bound to Rust by matching example
rows, not a parser refinement":

> bound to Rust by decision vectors over every declaration list of at most four
> declarations (`QCore.AxisDeclarationCoverage.every_short_list_is_a_row`;
> `compiler/tests/axis_declaration_vectors.rs`), and by token vectors for the
> grammar of the two declaration forms (`QCore.AxisDeclarationGrammar`,
> `compiler/tests/axis_declaration_grammar_vectors.rs`). The correspondence with
> the Rust code is compared, not proved, and the lexer is a premise.

R05, `remaining_boundary`, replacing "it is not a parser refinement":

> its token grammar is proved in Lean (`QCore.AxisDeclarationGrammar.accepted_iff`)
> and compared with `parser.rs` on 1,953 token lists; the lexer, the source
> parser's cut into declarations and the Rust correspondence stay premises

## Files

- `proof/QCore/AxisDeclarationCases.lean`, `proof/QCore/AxisDeclarationCoverage.lean`,
  `proof/AuditAxisDeclarationCases.lean`.
- `proof/QCore/Vectors/AxisDeclarationCasesVectors.lean`, `proof/QCore.lean`:
  generated.
- `crates/qcore-frontend/tests/vectors/axis_declaration_cases.vectors.json`, from
  `scripts/make_vectors.py` in this directory.
- `compiler/tests/axis_declaration_vectors.rs`.

Likely to conflict: `proof/QCore.lean` and `docs/reports/INDEX.md`. Regenerate them.

## Gate

Scoped gate at `08be4eaf1` against base `93f777dc8`, for both cards. The commit
after it changes only this section. Logs are private, under `private/gate/` and
`private/logs/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --check` | 0 | |
| Clippy (2 steps) | 0, 0 | |
| Lean audits | 0 | 756 audits; these cards add 2 |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 830 units, 11,240 passed, 0 failed, 27 ignored |
| two reevaluation probes | 0, 0 | |
| Clippy 1.100.0, `qcore-compiler` and `qcore-frontend`, Linux and `x86_64-pc-windows-msvc` | 0, 0 | |
| LLP64 fixture scan | 0 | 0 counted |

Not run: the full or landing gate, provider tests, and the tests on Windows.
