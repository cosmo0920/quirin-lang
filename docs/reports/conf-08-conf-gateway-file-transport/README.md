# CONF-08: `__builtin_FILE` answered from the compile-task identity

Card CONF-08, rank 7 of the live conformance queue (row R10; background in
[conformance reconciliation](../conformance-reconciliation/README.md)). Base
main `0a17d0991`. It implements CONF-GATEWAY-FILE-TRANSPORT's soundly
implementable part, retires that tracker, and registers the remainder as two
named successors.

## Increment

A declared-file unit's `__builtin_FILE` and `__builtin_FILE_NAME` are now
answered with the input word the compilation database spells, where before
every such unit was refused. The gateway's syntax and typed-AST phases still
read the authoritative `-E -P` text from standard input, so its digest and the
pinned identities do not move. Each frontend phase of a `DeclaredFile` unit now
carries `-fmacro-prefix-map=<stdin>=<spelled>`. An occurrence is admitted only
where that answer is provably the direct compile's: it must be presumed in the
spelled input in the unit's line-marked stream. Header-borne occurrences,
`#line` renames, macro-made `#`s and `__builtin_FILE_NAME` against a spelled
input with a directory part are still refused, never guessed. A
standard-input (anonymous) unit is still refused. The pinned `HistoricalStdin`
route keeps its declared exemption (constraint 11).

## Check before building

At base the gap was open as stated. `CSourceInput::rejects_source_location_builtins`
returned true for every input but `HistoricalStdin`, and
`crates/qcore-audit/tests/compile_options.rs` pinned that a declared unit
holding `__builtin_FILE` is rejected. No tracked baseline or report records the
refusal text (`git grep "answered after preprocessing"` finds only the two test
and source files). The Fluent Bit tree at the pin `da48bebbd` contains no
`__builtin_FILE` at all (`git grep` over `*.c`/`*.h`), and neither does
`third_party/libevent`.

## Why a prefix map, and what it cannot answer

Measured with Clang 21.1.8 on a probe unit, `src/w.c`:

| unit | `strlen(__builtin_FILE())` | `strlen(__builtin_FILE_NAME())` |
|---|---|---|
| direct compile of `src/w.c` | 7 (`src/w.c`) | 3 (`w.c`) |
| `-E -P` text on stdin | 7 (`<stdin>`; the same length by coincidence) | 7 (`<stdin>`) |
| stdin plus `-fmacro-prefix-map=<stdin>=src/w.c` | 7 (`src/w.c`) | 7 (`src/w.c`) |
| the same from `src/`, spelled `w.c` | 3 | 3 (correct) |

Clang applies the macro prefix map to the whole presumed name for
`__builtin_FILE`, and to its last component for `__builtin_FILE_NAME`. The
last component of `<stdin>` is `<stdin>` itself, so the map gives
`__builtin_FILE_NAME` the full spelling. That is correct only when the
spelling has no directory part. With `-fmacro-prefix-map` added, the JSON AST
of a unit without these builtins is byte-identical to the one without it,
apart from the run-varying `id` pointers (checked on a unit with an anonymous
struct and enum, whose `unnamed at <stdin>:L:C` spellings are unchanged).

Under `-E -P` a header's text reaches the frontend with no markers, so the map
would answer a header-borne occurrence with the main file's name. A direct
compile answers with the header's name. In C, Clang answers with the presumed
file at the expansion location, which is the latest line marker in the
line-marked `-E` stream. The admission reads that stream for this reason.

## What changed

* `crates/qcore-c-gateway/src/legacy_source_location.rs` (new, `legacy_c::source_location`):
  * `frontend_source_location_flag`: the map, for `DeclaredFile` only.
  * `scan`: a per-line identifier scanner over preprocessed output. It skips
    string and character literals, pp-numbers (C23 digit separators included)
    and comments. With markers, it records each occurrence's presumed file as
    the escaped body of the latest column-0 marker. Without markers, it counts
    every line holding a `#` outside a literal that is not a `#pragma` line.
  * `declared_file_facts`, the pure `decide` and `Decision`.
  * `admit_source_location_builtins`, called from `preprocess_plain`. Text
    without the substring `__builtin_FILE` returns at once and spends no Clang
    run. Otherwise a `DeclaredFile` unit gets one line-marked run, counted in
    `plain_preprocessing.clang_invocations`.
* `legacy_c.rs`:
  * `append_frontend_flags` appends the map. It is the frontend-flag hook that
    `validate_syntax`, `typed_c_ast` (all four transports), `c_numeric_obligations`,
    `bit_count_paths`, `index_extent` and `deep_ast_transports` already share.
  * `rejects_source_location_builtins` is now true only for `AnonymousText`,
    whose refusal text is unchanged.
* `legacy_preparation.rs`: `preprocess_plain` runs the admission after the
  existing filename scan.
* Rule [11ab](../../agents/source-identity.md#constraint-11ab) (new,
  `topic: source-identity`) records the transport and its two do-nots.

### The decision

`decide(facts)` returns `NoOccurrence` when the text holds no occurrence. With
an occurrence, it returns:

* `HistoricalExemption` on `HistoricalStdin`;
* `RefusedAnonymousText` on `AnonymousText`;
* on `DeclaredFile`, in order:
  1. `RefusedForgedMarker` when a stray `#` is present;
  2. `RefusedUnpairedStreams` when the marked stream is missing or carries a
     different builtin sequence;
  3. `RefusedPresumedElsewhere` when any occurrence is not presumed in
     `marker_spelling(spelled)`;
  4. `RefusedFileNameWithDirectory` when `__builtin_FILE_NAME` meets a
     spelling containing `/`, `\` or `:` (the same on every host);
  5. otherwise `Answered`.

Only the first three outcomes admit.

The forgery check exists because a header can write `#define FORGE HASH 1
"src/unit.c"`. Measured: Clang prints the forged line as `# 1 "src/unit.c"` at
column 0 in the `-E -P` text and indented by one space in the `-E` text. A
reader that took the forged line as a real marker would relabel the header's
occurrence as main-file. Clang prints no directive but `#pragma` into `-E -P`
output, so any other `#` there was made by a macro. Refusing on it is stricter
than needed, and it does not depend on where Clang places the forged line in
the marked stream.

Marker names are compared in Clang's escaped spelling. Only `\` and `"` are
escaped here. A name that Clang would escape further (a control character or
non-ASCII) never matches, so it is refused.

## Lean

`proof/QCore/SourceLocationBuiltins.lean` ([audit](../../../proof/AuditSourceLocationBuiltins.lean)):

| theorem | statement |
|---|---|
| `unmapped_file_is_wrong` | without the map, `__builtin_FILE` answers `<stdin>`, never the direct answer for a declared input not itself named `<stdin>` |
| `mapped_answer_is_spelled` | with the map, both builtins answer the spelled input |
| `last_component_of_bare` | a spelling with at most one component is its own last component |
| `answered_agrees_with_direct` | when `admission` of a declared unit's measured facts is `answered`, the mapped frontend and the direct compile agree on every occurrence |
| `presumed_elsewhere_is_refused` | an occurrence presumed in any other file is never answered |
| `anonymous_text_is_refused` | a standard-input anonymous unit with an occurrence is never admitted |
| `answered_requires_every_check` | `answered` implies a declared file, no forged marker, paired streams, all occurrences main-presumed, and no `FILE_NAME` against a directory |
| `declared_file_admits_only_when_answered` | for a declared file with an occurrence, admission is exactly `answered` |
| `historical_exemption_only_on_historical` | the exemption is reached only on `HistoricalStdin` |

`admission` is Rust's `decide`. The two are bound by the 17
`decision-vectors/1` rows of
`crates/qcore-c-gateway/tests/vectors/source_location_builtins.vectors.json`
(generated `QCore.Vectors.SourceLocationBuiltinsVectors.decide_vectors_hold`,
`by decide`) and by `legacy_c::source_location::tests::decide_vectors_hold`.

The model takes three Clang behaviours as trusted frontend facts and does not
re-derive them:

* the map semantics measured above;
* the presumed-file reading of markers;
* Clang's marker escaping.

The pairing of the two streams is checked rather than assumed (`streamsPair`).
Every theorem depends only on `propext`/`Quot.sound` or on no axioms, with no
`sorry` and no project axioms.

## Controls

The Clang controls are in `crates/qcore-c-gateway/tests/unit/legacy_source_location.rs`
(module `legacy_c::source_location::tests`). They decide admission, not a
verdict, so they are not a verdict-locked integration suite. Each admitted unit carries a `_Static_assert`
that spells the direct compile's answer character by character, so the
gateway's own syntax phase accepts the unit only if its frontend gives the
same answer.

| control | base | tip |
|---|---|---|
| declared `src/unit.c`, `__builtin_FILE` asserted `src/unit.c` | refused (input identity) | admitted; plain stage 2 Clang runs |
| the same asserting `<stdin>` | refused (input identity) | `ProductionParserRejected` (the frontend no longer answers `<stdin>`) |
| typed AST of `char probe[strlen(__builtin_FILE())+1]` | refused | `char[11]` (direct: `char[11]`; stdin: `char[8]`) |
| `__builtin_FILE_NAME`, spelled `unit.c` from `src/` | refused | admitted, asserted `unit.c` |
| `__builtin_FILE_NAME`, spelled `src/unit.c` | refused | refused, `directory part` |
| occurrence in an included header | refused | refused, presumed elsewhere |
| macro from a header expanded in the unit | refused | admitted, asserted `src/unit.c` |
| `#line 40 "other.c"` before the occurrence | refused | refused, `#line` rename |
| `#line 40` (renumbering only) | refused | admitted |
| macro-forged marker in a header | refused | refused, macro-made `#` |
| anonymous (standard-input) text | refused | refused, same text |
| `HistoricalStdin` | admitted | admitted; 1 Clang run |
| declared unit without the builtin | 1 Clang run | 1 Clang run |

The same file's tests without Clang check:

* the marked reader's presumed file per occurrence;
* that literals, comments, longer names and pp-numbers are not occurrences;
* that an unterminated literal is refused;
* stray-`#` and `#pragma` handling;
* the escaped Windows spelling (`src\unit.c`);
* that `./src/unit.c` is not `src/unit.c`;
* the unpaired cases;
* the flag for each transport.

### Two pinned tests move by design

* `qcore-audit/tests/compile_options.rs`,
  `units_without_a_declared_file_reject_constructs_they_cannot_answer`: the
  anonymous half is unchanged. The declared half asserted a refusal and now
  asserts admission of a unit whose `_Static_assert` checks the answer
  `src/unit.c`.
* `qcore-audit/tests/configured_cli.rs`: the test is renamed from
  `deferred_source_location_builtins_reject_instead_of_answering_for_the_wrong_file`
  to `deferred_source_location_builtins_are_answered_from_the_declared_file_and_stay_unknown`.
  * At base, the configured CLI refused the unit as an input-identity gap.
  * At tip, it reaches analysis, and the function `where` stays **Unknown** on
    the resource route's own boundary: ``unsupported: `__builtin_FILE` is the
    Clang extension node SourceLocExpr, which no resource contract or route
    models``.

No verdict moves toward Safe.

### No adversarial enrolment

The refusal happens before analysis: `validate_unrestricted_c11` returns
`Err`, not a verdict. The adversarial never-Safe harness runs only anonymous
text and panics on a Clang-side `Err`, so a case there cannot express this
refusal. The Clang controls above carry the refusals instead.
Rule 11ab is `topic: source-identity`, so the enrolment test does not require
an adversarial case for it.

## Pinned identities and production verdicts

`CompileTaskIdentity` records the compile record, `source_input`, the declared
options and the preprocessed digest, not the frontend argv, so no identity
changes. The text without the builtin is unchanged too: no extra Clang run
(control above), and a JSON AST that is identical except for its run-varying
ids. No pinned unit was refused on this ground at base: no tracked record holds
the refusal text, and the pinned Fluent Bit and libevent sources hold no
occurrence. So no production verdict is predicted to move. No production audit
was run; the scoped gate's corpus and lock tests are the check (gate table).

## What stays open

* **CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND** (registered). Two kinds of
  occurrence are still refused rather than answered: header-borne or
  `#line`-renamed ones, and `__builtin_FILE_NAME` against a spelled input with
  a directory part. Compilation databases usually spell an absolute path, so
  the second is the common case. Both need the frontend to see the presumed
  file itself: a digest-bound line-marked copy, or a copy placed under a
  temporary root that is mapped back.
* **CONF-GATEWAY-SOURCE-LINE-BUILTINS** (registered, a finding outside this
  card's scope). `__builtin_LINE` and `__builtin_COLUMN` are answered from
  `-E -P` coordinates on every route and are never refused. Measured: a unit
  with `_Static_assert(__builtin_LINE() == 4, …)` after an `#include` compiles
  directly but is rejected through the stdin `-E -P` text, which evaluates
  `2 == 4`. An array bound written with `__builtin_LINE()` would therefore be
  analysed at a size the program does not have.
* The resource route models no `SourceLocExpr` in a body. That is the existing
  extension-node boundary, and such a function stays Unknown.

## Row edits for the integrator

`docs/reviews/r0_3/acceptance.json` is outside the amendments schema. Apply
these edits, then regenerate the matrix.

* R10 `remaining_boundary`, replace
  `Syntax and typed-AST phases still read preprocessed text from standard input, so __builtin_FILE/__builtin_FILE_NAME reject (CONF-GATEWAY-FILE-TRANSPORT).`
  with
  `Syntax and typed-AST phases read the -E -P text from standard input; a declared file's __builtin_FILE/__builtin_FILE_NAME are answered from its spelled input through -fmacro-prefix-map and admitted only where presumed in that input (rule 11ab, CONF-08); header-borne or #line-renamed occurrences and __builtin_FILE_NAME against a directory part still reject (CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND), and __builtin_LINE/__builtin_COLUMN are answered from -E -P coordinates (CONF-GATEWAY-SOURCE-LINE-BUILTINS).`
* `open_followups`: remove the rank-7 entry `"area": "CONF-GATEWAY-FILE-TRANSPORT"`,
  or set its `trackers` to `["CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND"]`
  if the queue keeps R10's residual at that rank.

## Files likely to conflict

* `crates/qcore-c-gateway/src/legacy_c.rs`: a new `mod` line near
  `preparation`, `append_frontend_flags` and `rejects_source_location_builtins`.
* `crates/qcore-c-gateway/src/legacy_preparation.rs`: `preprocess_plain`.
* `crates/qcore-audit/tests/compile_options.rs` and `configured_cli.rs`.
* Generated files: `proof/QCore.lean`, `docs/agents/source-identity.md`,
  `docs/agents/README.md` and `docs/reports/INDEX.md`.

## Gate

The scoped card gate is `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 0a17d0991`
on tip `7a7da0b28`, with logs in `private/gate2/` (`gate.json`). All 8 steps
passed (`GATE_EXIT=0`). An earlier run on `23f04ea1d` failed two Python
checks: the audit was missing `decide_vectors_count`, and a new top-level
gateway suite had no verdict lock. Both were fixed by `2d7e15c60` (the controls
moved into the module's unit tests), and that run was stopped before its rust
suite.

| step | exit | counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (Linux, workspace) | 0 | |
| Lean (`check_lean_audits.py`, a proof root changed) | 0 | 705 audits |
| Python suite | 0 | 938 tests |
| rust suite (`run_test_binaries.py`) | 0 | 818 units, 11,709 passed, 0 failed, 27 ignored, 152 filtered |
| `reevaluation_probe` | 0 | |
| `reevaluation_followup` | 0 | |

Also run:

| check | exit | log |
|---|---|---|
| Windows-target Clippy (`--target x86_64-pc-windows-msvc`, `qcore-c-gateway` and `qcore-audit`, all targets) | 0 | `private/clippy-win2.log` |
| LLP64 fixture scan over the changed files | 0 (0 counted) | |
| `apply_amendments.py --check` | 0 | |
| `check_report_hygiene.py` | 0 | |
