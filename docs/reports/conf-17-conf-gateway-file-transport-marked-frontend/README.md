# CONF-17: `__builtin_FILE_NAME` against a directory part, and the analysis context's input identity

Card CONF-17, rank 7 of the live conformance queue (row R10). Base main
`ee7b6e8ae`. It implements the first sound slice of
CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND, retires that tracker, and
registers the remainder as CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND.

## Increment

A declared-file unit whose text names only `__builtin_FILE_NAME` is now
answered when its spelled input has a directory part. CONF-08 refused that
shape, and compilation databases usually spell such paths. The frontend's map
target is now computed from the text each launch pipes:

* if every `__builtin_FILE` spelling in the text starts `__builtin_FILE_NAME`,
  and the part after the last `/` is portable, the target is that last
  component (`-fmacro-prefix-map=<stdin>=unit.c` for `src/unit.c`);
* otherwise it is the whole spelling, as before.

The admission (`decide`) reads the same test over the same text. A text
naming both builtins against a directory part still refuses, as do header-borne
and `#line`-renamed occurrences.

The card also fixes a soundness defect in CONF-08's transport, found while
checking the gap. The analysed source context's own Clang reads built their
units with the default anonymous input, so they carried no map and answered
`<stdin>`. Those reads are `typed_access_path`'s unit AST, definition and
declaration reads, layout dump, constants and target query, plus
`link_call_type`'s view. Measured at base: for a unit admitted under
`src/unit.c`, the analysis AST of `char probe[__builtin_strlen(__builtin_FILE()) + 1]`
had type `char[8]`, while the direct compile gives `char[11]`. These reads now
carry the request's input identity.

## Check before building

At base the gap was open as stated:

* `decide` returned `RefusedFileNameWithDirectory` for any
  `__builtin_FILE_NAME` against a spelling containing `/`, `\` or `:`.
* `RefusedPresumedElsewhere` was returned for any occurrence not presumed in
  the spelled input.
* The control `builtin_file_name_answers_a_bare_spelling_and_refuses_a_directory`
  pinned the refusal.

Neither the pinned Fluent Bit tree at `66910c10a` (STATUS's pin) nor
`third_party/libevent` holds `__builtin_FILE` (`git grep` over `*.c`/`*.h`).

## Why this slice, and not the whole copy transport

The tracker's discharge asks for every frontend phase to read a digest-bound
copy that carries the presumed files. Two candidates were measured with Clang
21.1.8, and both would change the analysed unit's AST:

* **The line-marked `-E` text.** Markers add lines and bytes. JSON `offset`
  and `line` would no longer index the analysed `-E -P` text, and 13 gateway
  modules read `offset`.
* **The `-E -P` text written to a file.** Writing it under a temporary root
  mirroring the spelling, with a prefix map back, keeps offsets. But JSON
  `loc.file` and every anonymous type spelling then name the temporary path,
  for example `struct (unnamed struct at /tmp/…/src/w.c:3:1)`. Neither
  `-fmacro-prefix-map` nor `-ffile-prefix-map` remaps that spelling (measured).

A variant that keeps the spellings deterministic was found. It runs Clang from
a temporary root that holds the copy at the spelled relative path, or uses
`-Xclang -remap-file <P>;<copy>` for an absolute path the host has. That
measured `struct (unnamed struct at src/../inc/g.h:3:1)`, which is the direct
compile's spelling. But it needs every frontend launch to stop piping standard
input, and the per-thread launch caches (`clang_reuse`) key on that input.
Rather than that cross-cutting change, this card takes the slice that needs no
new transport: a map target chosen per launch from the text it reads. The
measurements above are recorded for the successor.

## What changed

* `crates/qcore-c-gateway/src/legacy_source_location.rs`:
  * `frontend_source_location_flags(input, text)` now takes the launched text.
  * New `answer_spelling`, `file_name_only` (the substring test) and
    `portable_last_component`.
  * `Scan` carries `file_name_only`.
  * `Facts` gains `file_name_only` and `last_component_portable`.
  * `decide` refuses `FILE_NAME` against a directory only when
    `!(file_name_only && last_component_portable)`.
* `legacy_c.rs`: `append_frontend_flags(command, text)` takes the text it
  pipes.
* Call sites pass that text:
  * `legacy_preparation.rs`: `validate_syntax` passes the preprocessed text.
  * `typed_c_ast.rs`: four launches and `declarations_command`.
  * `c_numeric_obligations.rs`: `typed_ast` passes `unit.source`.
  * `deep_ast_transports.rs`: a test helper.
  * Launches that read no unit text pass `""`, which keeps their argv:
    `c_numeric_obligations::target_model`, `bit_count_paths::analysed_target`
    and `index_extent::target_facts`.
* `typed_access_path.rs` (7 unit constructions) and `link_call_type.rs`
  (`view`): `input: request.input.clone()` (the defect fix).
* Rule [11ab](../../agents/rules/11ab.md): the new case, and two new
  "do not"s:
  * do not build an analysis-context unit without the request's input;
  * do not compute the target from any text but the piped one.

A text without `__builtin_FILE_NAME`-only spelling gets the same target as at
base, so every launch of a unit without the builtin keeps its base argv,
except the analysis-context reads of a `DeclaredFile` unit, which now carry
the map. CONF-08 measured that a JSON AST with the map is byte-identical to
one without it apart from run-varying ids. The cache keys (`UnitKey`) use the
request's `Debug`, which already held the input.

### Why the substring test is sound

`file_name_only(text)` is true only when the text spells `__builtin_FILE` at
least once and every such spelling continues `_NAME`. The lexer's occurrences
are a subset of those spellings, so a text it accepts holds no
`__builtin_FILE` occurrence. A literal or longer name (`"__builtin_FILE"`,
`__builtin_FILEX`) makes the test false, so the target stays the whole
spelling and the admission refuses, as before. The admission and every launch
compute the target from the same function of the same text: the unit's `-E -P`
text, which `validate_syntax` and the analysis context pipe.

### Why the last component is portable

Clang answers `__builtin_FILE_NAME` with `llvm::sys::path::filename` of the
presumed name in the host's style:

* POSIX splits at `/`;
* Windows splits at `/` and `\`, after a drive's root name.

The part after the last `/` is the answer on both exactly when it holds no `\`
and no `:`. It must also not be empty, `.` or `..`. Otherwise
`portable_last_component` is `None` and the unit refuses. `-fno-file-reproducible`
still keeps `remove_dots` off (FIX-WIN-BUILTIN-FILE). The map's
`replace_path_prefix` takes `filename(<stdin>) = <stdin>` to the component
verbatim.

## Lean

`proof/QCore/SourceLocationBuiltins.lean` ([audit](../../../proof/AuditSourceLocationBuiltins.lean)):

* `Facts` gains `fileNameOnly` and `lastComponentPortable`.
* `admission` gains the conjunct.
* New `answerSpelling` is Rust's `answer_spelling`.
* `declaredFacts` takes the two measured booleans.

| theorem | statement |
|---|---|
| `answered_agrees_with_direct` (restated) | when `admission` of a declared unit's facts is `answered`, and `fileNameOnly` implies every occurrence is `FILE_NAME` (`hfo`, the substring test's guarantee), the frontend mapped to `answerSpelling` agrees with the direct compile on every occurrence |
| `processed_answered_agrees_with_direct` (restated) | the same after Clang's path processing, for every target-style rewrite `norm` |
| `answer_spelling_without_file_name_only` (new) | the CONF-08 target is the `fileNameOnly = false` case |
| `file_name_only_with_directory_is_answered` (new) | with `fileNameOnly`, portability and every occurrence main-presumed, a non-empty unit is `answered` |
| `both_builtins_with_directory_are_refused` (new) | a unit holding both builtins against a directory part is never `answered`, whatever `fileNameOnly` the test measures under `hfo` |
| `presumed_elsewhere_is_refused`, `answered_requires_every_check`, `declared_file_admits_only_when_answered`, `historical_exemption_only_on_historical` | restated over the two new facts |

`admission` is bound to Rust's `decide` by the 32 `decision-vectors/1` rows of
`crates/qcore-c-gateway/tests/vectors/source_location_builtins.vectors.json`.
There are 8 new rows, and every existing row gained the two fields with its
expected outcome unchanged. Each theorem depends on `propext`, `Quot.sound`
and `Classical.choice` at most, or on no axioms. There is no `sorry` and no
project axiom (`gate_lean.py --module QCore.SourceLocationBuiltins --audit
AuditSourceLocationBuiltins.lean`, exit 0).

## Controls

All controls are in `crates/qcore-c-gateway/tests/unit/legacy_source_location.rs`.
Admitted units carry `_Static_assert`s that spell the direct answer character
by character.

| control | base | tip |
|---|---|---|
| `__builtin_FILE_NAME`, spelled `src/unit.c`, asserted `unit.c` | refused, `directory part` | admitted (the direct compile accepts it) |
| the same, spelled absolute | refused | admitted (refused on a host whose temp directory spells `\`) |
| the same asserting `src/unit.c` (the CONF-08 answer) | refused | `ProductionParserRejected` |
| `FILE_NAME` and `FILE` against `src/unit.c` | refused | refused, `directory part` |
| typed AST of `char probe[__builtin_strlen(__builtin_FILE_NAME()) + 1]`, `src/unit.c` | refused | `char[7]` (CONF-08 map: `char[11]`) |
| analysis context `definition_ast` of `char probe[__builtin_strlen(__builtin_FILE()) + 1]` | `char[8]` (`<stdin>`; test fails) | `char[11]` (direct) |
| header-borne occurrence, `#line` rename, forged marker | refused | refused (unchanged) |

Unit tests:

* `file_name_only_reads_every_builtin_file_spelling` covers literals, longer
  names and mixes.
* `the_portable_last_component_is_the_part_after_the_last_slash` covers `\`,
  drive-relative, `.`, `..` and empty names.
* `declared_file_facts_follow_both_streams` gains the directory, unportable,
  mixed and literal-spelling cases.
* `only_a_declared_file_carries_the_prefix_map` pins both targets.

The 25 `source_location` tests pass with the host Clang. They also pass with
`QCORE_CLANG` pointed at a wrapper that adds `--target=x86_64-pc-windows-msvc`.
A wrapper that always fails makes 16 of them fail, so the wrapper is the Clang
the tests run. `qcore-audit`'s `compile_options` (12) and `configured_cli`
(20) pass.

No adversarial enrolment: the refusals happen before analysis, as in CONF-08,
and rule 11ab is `topic: source-identity`.

## Pinned identities and production verdicts

No pinned test, vector expectation, lock or identity moves. The existing 24
vector rows keep their outcomes. `CompileTaskIdentity` does not record the
frontend argv. The pinned sources hold no occurrence, so no production
verdict is predicted to move. No production audit was run; the scoped gate's
corpus and lock tests are the check.

## What stays open

* **CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND** (registered). These shapes
  still refuse:
  * header-borne and `#line`-renamed occurrences;
  * `__builtin_FILE` and `__builtin_FILE_NAME` together against a directory
    part;
  * an unportable last component.

  Answering them needs a frontend that presumes the right file per
  occurrence. The measured candidate is the working-directory copy or
  `-remap-file` transport above, which keeps the direct compile's anonymous
  type spellings. CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND depended on the
  retired tracker and now depends on this one (amended).
* Frontend launches outside the gateway's analysis context that build their
  own `C11TranslationUnit` were not swept. They keep whatever input their
  caller gives, as at base. This is part of the successor's text.

## Row edits for the integrator

`docs/reviews/r0_3/acceptance.json` is outside the amendments schema.

* R10 `remaining_boundary`: replace
  `header-borne or #line-renamed occurrences and __builtin_FILE_NAME against a directory part still reject (CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND)`
  with
  `__builtin_FILE_NAME against a directory part is answered with the portable last component when the text names only it (CONF-17); header-borne or #line-renamed occurrences and both builtins against a directory part still reject (CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND)`.
  Apply the same edit to the copy in `acceptance_matrix.json`, or regenerate
  it.
* `open_followups` rank 7: set `area` and `trackers` to
  `CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND`, `status` to the new entry's
  title, and `evidence` to this README.
* The closed `CONF-GATEWAY-FILE-TRANSPORT` entry's `residual_trackers`:
  replace `CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND` with
  `CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND`.

## Files likely to conflict

* `crates/qcore-c-gateway/src/legacy_source_location.rs`: `Facts`, `decide`
  and `frontend_source_location_flags`. CONF-16 reuses the decision. The
  entry point `admit_source_location_builtins(unit, preprocessed)` is
  unchanged. A caller that builds `Facts` by hand needs the two new fields,
  and a caller of `append_frontend_flags` needs the text argument.
* `crates/qcore-c-gateway/src/typed_access_path.rs`: unit constructions.
* `typed_c_ast.rs`, `legacy_c.rs` (`append_frontend_flags`) and
  `link_call_type.rs`.
* Generated files: `docs/agents/source-identity.md`, `docs/reports/INDEX.md`.

## Gate

The scoped card gate is `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base ee7b6e8ae`
on tip `549178863`, with logs in `private/gate/` (`gate.json`). It exited 1
(`GATE_EXIT=1`). Every step passed except the rust suite, whose failures all
pre-date this card.

| step | exit | counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (Linux, workspace) | 0 | |
| Lean (`gate_lean.py`, `QCore.SourceLocationBuiltins` and its vectors) | 0 | 1 audit |
| Python suite | 0 | 938 tests |
| rust suite (`run_test_binaries.py`) | 101 | 829 units, 11,798 passed, 53 failed, 27 ignored, 152 filtered |
| `reevaluation_probe` | 0 | |
| `reevaluation_followup` | 0 | |

**The 53 rust failures are pre-existing on main.** They come from 29 units:
the `qcore-c-gateway` lib and 28 of its integration tests, with 50 distinct
test names. One example is `alias_aggregate::releasing_the_aggregate_never_discharges_its_opaque_member`,
which gets `Unknown` where `Unsafe` is expected, on a "sub-field custody is
unmodeled" diagnostic. With the base revision's `crates/qcore-c-gateway/src`
and `tests` checked out in this worktree, the same 29 units
(`cargo test -p qcore-c-gateway --no-fail-fast --lib --test …`,
`private/basefail.log`) fail exactly the same 50 test names, compared with
`diff`. The sources were then restored to the tip. No failing test is a
`source_location` test. The likely origin is base commit `ee7b6e8ae` ("restrict body
refutations to declared contracts only"), which this card does not touch.
This is recorded for the integrator, not repaired here.

Also run:

| check | exit | counts or log |
|---|---|---|
| `cargo test -p qcore-c-gateway --lib source_location` (host Clang 21.1.8) | 0 | 25 passed |
| the same with `QCORE_CLANG` adding `--target=x86_64-pc-windows-msvc` | 0 | 25 passed |
| `cargo test -p qcore-audit --test compile_options --test configured_cli` | 0 | 12 + 20 passed |
| Windows-target Clippy (`qcore-c-gateway`, `qcore-audit`, all targets) | 0 | `private/clippy-win.log` |
| `check_lean_audits.py` | 0 | 711 audits, `private/lean-audits.log` |
| `gen_decision_vectors.py --check`, `gen_rule_docs.py --check` | 0 | 70 vector files; 326 rule files |
| LLP64 fixture scan over the changed files | 0 | 0 counted |
| `apply_amendments.py --check`, `check_report_hygiene.py` | 0 | |
