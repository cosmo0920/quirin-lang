# CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND

This card covers the matrix follow-up of the same name, registered by
[CONF-17](../conf-17-conf-gateway-file-transport-marked-frontend/README.md)
(row R10, conformance queue rank 7). Base `93f777dc8`. Rule
[11ab](../../agents/rules/11ab.md) is amended; the Lean module is
`QCore.SourceLocationBuiltins`.

## 1. The gap

Clang answers `__builtin_FILE` and `__builtin_FILE_NAME` in the frontend, which
reads the `-E -P` text from standard input. One `-fmacro-prefix-map` target
gives one answer per launch, so the gateway refused three shapes:

- an occurrence presumed in a header or in a `#line` rename;
- both builtins together against a spelled input with a directory part;
- `__builtin_FILE_NAME` with a last component two hosts split differently.

## 2. The change

When every occurrence is presumed in one file `P` and the map does not answer
the unit, its frontend phases read a **copy** of the same bytes that Clang
opens as `P`. There is no prefix map, so Clang answers each occurrence as in
the direct compile.

| `P` | How Clang opens the copy |
|---|---|
| relative | `P`, from a working directory inside a fresh private directory that holds the copy |
| absolute | `-Xclang -remap-file -Xclang "P;<copy>"`, only when the host has `P`; nothing is written there |

- **Binding.** The admission records the text's length and SHA-256 with `P`.
  A launch over a text that names the builtin but does not begin with the
  admitted bytes is refused. So is a probe appended to the unit that names it,
  and so is one input and text presumed in two files within one process. Each
  copy is read back and its digest compared before Clang starts.
- **Escapes.** `P` is source text (`#line 1 "../../x.c"`). The working
  directory lies `escape_levels(P)` levels below the private directory, so no
  `..` leaves it. The directory is created fresh with mode 0700, so an entry or
  symlink planted under its name is never followed or reused.
- **Spellings.** `placement` accepts ASCII letters, digits and
  `_-./+=,~%\:`, no leading `-`, and at most 64 components. On Windows it also
  refuses device names, `:` and a trailing dot. Anything else stays refused.
- **Lifetime.** The copy is removed when the launch ends, fails or unwinds.
  Every launch has its own directory, so concurrent runs share nothing.
- **Unchanged units.** A unit the map answers, or one with no FILE builtin,
  keeps standard input, its arguments and its launch-cache keys. A copied
  launch sets a working directory, so `clang_reuse::LaunchCache` never stores
  it. A copied unit's certificate input identity also names `P`.

The admission is held in the process (`frontend_copy::ADMISSIONS`), not in
`CSourceInput`. The fragment linker matches that type exhaustively, and its
files were outside this card.

### Launch sites swept

| Site | Result |
|---|---|
| `legacy_preparation::validate_syntax`; four launches in `typed_c_ast`; `c_numeric_obligations::typed_ast`; a `deep_ast_transports` test helper | read through `append_frontend_text` |
| `c_numeric_obligations::target_model`, `bit_count_paths`, `index_extent` | read no unit text; arguments unchanged |
| `typed_access_path`, `link_call_type`, `layout_extents` | go through the launches above |
| `qcore-audit/src/projection.rs`: the bounds, null and loop-measure view, and the data-only member view | **defect fixed**, below |
| `member_prepass`, `outer_selection` | the gateway route uses the launches above; their own fallback already refuses the builtins (CONF-16) |
| `ffi_layout`, `loop_owner_*`, `library_version`, `typed_dispatch_census`, the OpenSSL plugin | read real files or generated text; unchanged |
| `function_fragment.rs` symbol reader | not edited; follow-up below |

**Defect found.** The two `projection.rs` views were rebuilt with the anonymous
input. They answered `<stdin>` even for units CONF-08 and CONF-17 admit through
the map: `char probe[__builtin_strlen(__builtin_FILE()) + 1]` was `char[8]` to
the bounds property where the direct compile gives `char[11]`. They now use
`PreparedTranslationUnit::frontend_input`, which stays anonymous unless the
analysed text names `__builtin_FILE`.

## 3. Lean

| Theorem | Statement |
|---|---|
| `copied_answered_agrees_with_direct` | a unit admitted by the copy has one presumed file, and the copy frontend agrees with the direct compile on every occurrence |
| `processed_copied_agrees_with_direct` | the same after Clang's path processing |
| `answered_by_copy_requires_every_check` | the copy needs a declared file, paired streams, no forged marker, no coordinate builtin, one presumed file and a transportable spelling |
| `several_presumed_files_are_refused` | two presumed files are never admitted |
| `without_a_copy_only_the_map_answers` | an untransportable file keeps its refusal |
| `mapped_units_keep_standard_input` | the copy facts change no unit the map answers |
| `the_walk_stays_inside_the_root`, `one_level_fewer_leaves_the_root` | `escapeLevels` is enough, and is the least that is |
| `declared_file_admits_only_when_answered` (restated) | a declared unit is admitted only by the map or by the copy |

The older theorems are restated over the two new facts. `decide` is bound by 47
vector rows (15 new; the 32 old rows keep their outcomes) and `escape_levels`
by 8.

Three things are trusted and only measured: Clang names a main file by its
operand, `-remap-file` keeps the remapped file's name, and a directory created
fresh holds no symlink.

## 4. Controls

The Clang controls are in
`crates/qcore-c-gateway/tests/unit/legacy_source_location.rs`. Admitted units
carry assertions that spell the answer, and a direct compile with the
configured Clang must accept them too.

| Control | Base | Tip |
|---|---|---|
| header occurrence: `src/h.h`, `src/../inc/g.h`, `../src/h.h`, absolute | refused | the direct answer |
| `#line` rename: `other.c`, `gen/../lib/parse.y`, `../../../../escaped.c` | refused | the direct answer; nothing written above |
| both builtins against `src/unit.c` | refused | the direct answer |
| a header asserting the unit's name or `<stdin>` | refused | rejected by Clang, as directly |
| occurrences presumed in two files | refused | refused |
| rename to an absent absolute path, `<stdin>`, `-x.c`, `@x.c`, `a b.c`, an empty name, a non-ASCII name | refused | refused |
| forged marker, `__builtin_LINE`/`__builtin_COLUMN`, anonymous text | refused | refused |

`every_phase_of_a_copied_unit_reads_the_copy` covers the analysis context's
definition, constants, layout and probe reads, the link reader and the numeric
AST. During development it caught a real bug: a writer closure owned the copy
and removed it before Clang opened it.

`crates/qcore-c-gateway/tests/unit/legacy_frontend_copy.rs` covers escapes,
planted symlinks, tampering, cleanup, concurrency and the admission record.
`crates/qcore-audit/tests/source_location_views.rs` covers the two rebuilt views.

### Mutations

[`scripts/mutations.py`](scripts/mutations.py) removes each new check in turn:
all 25 mutations are caught, with green runs before and after
([log](artifacts/mutations.txt)). The first run left three survivors. Two
showed that the absolute-path controls skipped themselves, because the fixture
directory's name held parentheses; the fixtures were renamed. The third was a
mutation that removed nothing, and was corrected.

## 5. AST changes and moved rows

`the_copy_changes_only_the_file_spelling` compares the typed AST read from the
copy with the one read from standard input. Apart from run-varying node ids,
only the file's name differs: `<stdin>` becomes `P` in locations and in
anonymous type names, for example `struct (unnamed struct at src/h.h:1:1)`.
Offsets, lines, columns and all other types are equal.

**No row moves.** `git grep` for `__builtin_FILE` and `__FILE_NAME__` finds
nothing in `third_party/libevent` (`d82464a2`). In Fluent Bit `66910c10a` it
finds one file, `lib/nghttp2-1.65.0/src/shrpx_log.h`, a C++ header that no
audited C unit reads. No pinned unit therefore takes the copy. No production
audit was run.

## 6. What stays open

- `CONF-GATEWAY-FILE-SEVERAL-PRESUMED-FILES` (registered): occurrences in two
  files, and spellings `placement` rejects.
- `CONF-GATEWAY-FILE-LINK-SYMBOL-READER-INPUT` (registered): the fragment
  linker's symbol reader builds an anonymous unit, so it still answers
  `<stdin>` for a unit the map answers. Read in the source, not measured.
- `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND` stays open and no longer waits for
  this card.
- One file analysed twice in one process with the same analysed text but two
  presumed files is refused the second time.

## 7. Row edits for the integrator

`docs/reviews/r0_3/acceptance.json`, R10 `remaining_boundary`: replace

> header-borne or #line-renamed occurrences and both builtins against a directory part still reject (CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND)

with

> header-borne or #line-renamed occurrences and both builtins against a directory part are answered from a digest-bound copy Clang opens as the one presumed file (CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND, discharged); occurrences presumed in several files and spellings the copy cannot present still reject (CONF-GATEWAY-FILE-SEVERAL-PRESUMED-FILES)

In `open_followups` rank 7 and the two closed entries' `residual_trackers`, the
successor is `CONF-GATEWAY-FILE-SEVERAL-PRESUMED-FILES`. The row's status is not
proposed to change.

## 8. Checks

The scoped gate `scripts/gate_scope.py --base 93f777dc8` ran once, on
`ddc3d1202`, and **exited 1** with two failures. Both were inventory guards that
ask for new entries. The entries were added afterwards and the failing parts
rerun; the whole gate was not rerun.

| Gate step | Exit | Counts |
|---|---|---|
| submodules, fmt, Clippy, two probes | 0 | |
| Lean | 0 | 2 audits |
| Python suite | 1 | 939 tests, 1 failure: `test_every_remaining_tree_walk_in_the_tests_is_a_reviewed_one` |
| Rust suite | 101 | 878 units, 12,911 passed, 1 failed, 28 ignored: `every_static_a_build_could_read_is_classified` |

| Rerun after the fixes | Exit | Counts |
|---|---|---|
| Python suite, whole | 0 | 939 tests |
| `qcore-c-gateway --lib` with `cfg_reuse source_location frontend_copy` | 0 | 54 passed |

`frontend_copy::ADMISSIONS` is classed `Memo` for CFG reuse: an entry is written
before its unit is analysed, and a second transport for the same input and text
is refused. The two directory walks read temporary directories the test makes.

| Other check | Exit | Counts |
|---|---|---|
| gateway `source_location` and `frontend_copy` tests: host, `x86_64-pc-windows-msvc`, `i686-pc-windows-msvc` | 0 | 43 passed each |
| `source_location_views`, the same three targets | 0 | 2 passed each |
| `compile_options`, `configured_cli` | 0 | 12 and 20 passed |
| Clippy 1.100.0, `qcore-c-gateway` and `qcore-audit`, all targets, host and Windows-MSVC | 0 | |
| `check_lean_audits.py` | 0 | 754 audits |
| LLP64 fixture scan | 0 | 0 counted |

The Windows runs are Linux Clang with a Windows target. No Windows host ran
these tests, so the copy's path handling there is not observed.
