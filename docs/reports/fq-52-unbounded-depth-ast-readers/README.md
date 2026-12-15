# UNBOUNDED-DEPTH-AST-READERS (card FQ-52)

USER DIRECTION 2026-12-13: "Launch a card for the remaining named followups."
Card FQ-52 of the rolling follow-up queue (FT-3 Batch L, effort S, area
gateway). Base `24d4db098`. Gateway rule 13r is amended in place; no new rule
id, no provider or contract change. The card discharges
`UNBOUNDED-DEPTH-AST-READERS`, registered by
[DEEP-AST-TRANSPORTS-AND-WALL-TIME](../archive/language-and-tooling/deep-ast-transports-and-wall-time/README.md).

**Increment.** The two Clang JSON readers that parsed with `serde_json`'s
recursion limit disabled and no depth check (the typed dispatch census and
the bounds side pass) now read Clang's output through one depth guard,
`deep_unit_ast::DepthGuard`. The guard counts nesting with rule 13o's own
scan and refuses with a named reason as soon as the text would nest past
`ADMITTED_DEPTH` (256). A document within the bound reads exactly as before.
A deeper one is a recorded census failure, or a bounds `Unknown`, instead of
a stack overflow. Every Clang JSON transport now reads nothing beyond 256
levels. `QCore.DeepAstTransports` models the guard, with 8 new audited
theorems. A depth census of the pinned Fluent Bit `046accf6` build finds no
route unit beyond the bound, so no verdict moves.

## 1. Check before building

`git log --oneline 24d4db098 --grep UNBOUNDED-DEPTH-AST-READERS` lists only
the registering commit `d0704ad15`. At base:

* `typed_dispatch_census::read_unit` parsed Clang's stdout with
  `disable_recursion_limit()` and no depth check, on a 256 MiB thread. Its
  `UnitSeed`, `NodeSeed` and `SkipSeed` recurse once per JSON level, and so
  do the later `walk` and `accesses` and the drop of `Node`.
* `index_extent::selected_ast`, under `analyze_bounds_preprocessed`'s
  256 MiB `ANALYSIS_STACK`, did the same through `TopSeed` / `InnerSeed`
  (`Value` and `IgnoredAny`, both recursive).
* `deep_ast_transports::TRANSPORTS` recorded both as `Bound::OwnStack`, and
  `QCore.DeepAstTransports.readsUnder .ownStack _ = true`.

So the follow-up was open as written, with no `depends_on`. The DISCHARGE
line has two options. The card takes the first one, applying rule 13o's
bound, because a measured per-level stack cost cannot cover "any depth Clang
can emit": Clang has no nesting limit of its own.

## 2. The change (rule 13r, amended)

* **`deep_unit_ast.rs`.**
  * `DepthScan` is the byte scan of `QCore.DeepUnitAst.step`. `depth` and
    `from_reader` now share it; before, each had its own copy of the loop,
    and the extraction preserves behaviour.
  * `DepthGuard<R: Read>` feeds every byte it passes on to the scan. When
    the deepest nesting exceeds `ADMITTED_DEPTH`, that `read` returns
    `io::Error::other(DEPTH_REFUSAL)` and does not deliver the chunk, and
    every later `read` refuses too. The parser therefore never sees an
    opening bracket past level 256.
  * `refused_for_depth` tells the guard's refusal from any other parse
    error.
  * `DEPTH_REFUSAL` is the reason text: "Clang AST JSON nests beyond the
    admitted depth of 256 levels (rule 13r)".
* **`typed_dispatch_census.rs`.**
  * The parse moves into `parse_unit(input, root, options)`, which reads
    through the guard and still runs on the reader's 256 MiB thread. Its
    `PARSE_STACK` is now `deep_unit_ast::PARSE_STACK`, the same value.
  * A depth refusal becomes the failure text `DEPTH_REFUSAL`. Other parse
    errors keep `unsupported Clang AST JSON: …`.
  * After the refusal the reader drops Clang's stdout, and Clang can then
    die on the closed pipe. `read_unit` therefore returns the depth refusal
    before it reads Clang's exit status, so "Clang AST rejected the unit"
    cannot mask it. The unit is recorded in `TypedFacts::failures` as any
    unreadable unit is, never skipped.
* **`index_extent.rs`.**
  * The parse moves into `select_declarations(input, wanted)`, which reads
    through the guard on the side pass's own stack.
  * `selected_ast` maps a refusal to `DEPTH_REFUSAL`. The route's
    `record_bounds` already publishes an `Err` as a `bounds-import-failure`
    row with verdict `Unknown`, so a refused unit is `Unknown`, never
    `Safe`.
* **`deep_ast_transports.rs`.** `Bound::OwnStack` is replaced by
  `Bound::Guarded`. The module documentation and the inventory rows change to
  match, and the Lean binding test maps the new bound to `.guarded`.
* **Rule 13r** (`docs/agents/rules/13r.md`, summary and text). The
  regenerated `docs/agents/gateway.md` and `docs/agents/README.md` follow.

Fail-closed: within the bound the bytes, the parser and the readers are
unchanged, so every reading is the same. Beyond the bound the only outcome is
the named refusal. No reading is truncated, because the parse aborts with an
error and nothing it built is published.

## 3. Lean parity (`QCore.DeepAstTransports`)

`Bound.ownStack` is replaced by `Bound.guarded`, with
`readsUnder .guarded d = decide (d ≤ admittedDepth)`. The new theorems, all
audited in `proof/AuditDeepAstTransports.lean` (no `sorry`, no project
axioms):

| Theorem | States |
|---|---|
| `a_guarded_transport_reads_the_band` | a guarded transport reads exactly what rule 13o's `reads` reads |
| `every_transport_is_bounded` | every transport of the inventory reads nothing beyond 256 levels |
| `the_guarded_transports` | exactly the census and the bounds side pass are guarded |
| `guarded_edges` | 256 levels are read, 257 refused |
| `step_deepest_mono`, `foldl_deepest_mono` | the scan's deepest count never decreases |
| `guardRun_eq` | the guard (`guardRun`: pass each character while the deepest count stays within the bound, otherwise `none`) refuses exactly when the whole stream's scan crosses the bound |
| `the_guard_passes_iff_within_the_bound` | the guard passes a text exactly when `readsUnder .guarded (depth text)` |

`nothing_beyond_the_bound` loses its hypothesis `b ≠ .ownStack`: it now holds
for every bound. Audit count: 24 theorems in `AuditDeepAstTransports.lean`,
16 before.

**Rust binding.** `deep_ast_transports::tests::lean_transports_are_the_rust_transports`
checks the inventory against the Lean list. `DepthScan` is
`QCore.DeepUnitAst.step`, and the existing `depth_vectors_hold` and
`lean_depth_vectors_are_the_rust_vectors` still pass through the shared
`depth`. The guard test also runs every `DEPTH_VECTORS` row, checking its
Lean `reads` column.

## 4. Controls

Every deep document is generated in the test. None is committed.

| Test | Shows |
|---|---|
| `deep_unit_ast::tests::the_depth_guard_reads_the_bound_and_refuses_beyond_it` | at chunk sizes 1, 7 and 64 KiB: the vectors, 1/128/256 levels read to the value rule 13o reads; 600 `[` inside a string do not count; 257 and 1,024 levels refused by name; a malformed deep text keeps the parser's own error |
| `typed_dispatch_census::depth_guard_tests::a_unit_at_the_bound_is_read_whole` | a synthetic unit at exactly depth 256 is read and its function `a.c\|f` recorded |
| `typed_dispatch_census::depth_guard_tests::a_unit_one_level_beyond_the_bound_is_refused_by_name` | depth 257 is refused with exactly `DEPTH_REFUSAL`; a malformed shallow unit keeps `unsupported Clang AST JSON:` |
| `typed_dispatch_census::depth_guard_tests::read_units_records_a_too_deep_unit_as_a_named_failure` | end to end through Clang 21: an 80-arm `else if` chain (173 levels, the band) is read; a 300-arm chain (613 levels) is recorded in `failures` with `DEPTH_REFUSAL` |
| `index_extent::depth_guard_tests::a_unit_at_the_bound_is_read_whole` | at depth 256, with the deep body in the wanted or in an unwanted definition: read, and the wanted definition is kept equal to the document's |
| `index_extent::depth_guard_tests::a_unit_one_level_beyond_the_bound_is_refused_by_name` | depth 257, both placements: refused by name; malformed: not a depth refusal |

## 5. Census: does the bound refuse any route unit?

The census runs Clang's whole-unit dump (`-fsyntax-only -w -Xclang
-ast-dump=json`, each compile command's own arguments) and counts the depth
as `serde_json` does:
[`census/census.py`](census/census.py) and [`census/jdepth.c`](census/jdepth.c).
It covered every record of the pinned `046accf6` preparation
(`private/fb-046accf6`, a git checkout at
`046accf6aded7906f66a1baf0202da349e521736`, Clang 21.1.8). Results are in
[`census/census-046accf6.json`](census/census-046accf6.json).

* Fluent Bit production: 1,412 records. Two are assembler files that Clang
  does not dump: `huf_decompress_amd64.S` and `lj_vm.S`. Three records lie
  beyond 256, all vendored code that no route selects:
  `lib/nghttp2-1.65.0/lib/sfparse.c` (345),
  `lib/mpack-amalgamation-1.1.1/src/mpack/mpack.c` (277) and
  `lib/wasm-micro-runtime-WAMR-2.4.1/core/iwasm/interpreter/wasm_loader.c`
  (275). The next deepest is `lib/onigmo/regparse.c` at 125.
* Monkey: 142 records, deepest 60.
* Route selections, joined with the census:

  | Selection | Deepest unit |
  |---|---|
  | `system-selection.json` (8 files) | 93 |
  | `system-teardown-selection.json` | 107 |
  | `tail-pause-selection.json` | 107 |
  | `core-throttle-selection.json` | 107 |
  | `plugin-selection.json` | 70 |
  | `cmetrics`, `ctraces`, `librdkafka`, `chunkio`, `cfl` units | at most 82 |

  The typed census's paths (`src`, `plugins`, `lib/monkey`, `include`, per
  the W47 runner) reach at most 107. Some selection files name units that
  are not in this build's database; this census has no depth for them.
* The pinned corpus route (Fluent Bit `66910c10`, 185 analyses) was measured
  by the registering card: deepest `rdhttp.c` at 223 to 224, within the
  bound. No `66910c10` compile database exists on this host, so it was not
  measured again.

So the guard refuses no unit that any route or census path reads. The guard
leaves every document within the bound byte-for-byte as it was
(`guardRun_eq`, and the controls above), so no pinned verdict, lock, vector
or expectation moves, and none was re-pinned. No full route run was made,
because the audit queue was busy.

## 6. What stays open

Nothing of `UNBOUNDED-DEPTH-AST-READERS`: it is retired. The census found
three vendored units beyond the bound. Every transport refuses them, so
selecting one would give `Unknown`, never `Safe`. They are registered as
`VENDORED-UNITS-BEYOND-ADMITTED-DEPTH`, a precision follow-up.

## 7. Findings

* The census's Clang path could mask a refusal: after the guard refuses,
  Clang dies on the closed pipe, and `read_unit` checked Clang's exit status
  before the parse result. The card returns the depth refusal first. Other
  parse errors keep their previous order.
* The registering report's "no document beyond 256 levels" covered the route
  units only. The whole `046accf6` tree has three such units (section 5).

## 8. Files likely to conflict

`crates/qcore-c-gateway/src/{deep_unit_ast,deep_ast_transports,typed_dispatch_census,index_extent}.rs`,
`proof/QCore/DeepAstTransports.lean`, `proof/AuditDeepAstTransports.lean`,
`docs/agents/rules/13r.md` and the generated `docs/agents/gateway.md`,
`docs/agents/README.md` and `docs/reports/INDEX.md`.

## 9. Gate

| Command | Exit | Notes |
|---|---|---|
| `gate_slot.py lean -- gate_lean.py --module QCore.DeepAstTransports --audit AuditDeepAstTransports.lean` | 0 | 24 theorems audited, no project axioms |
| `gate_slot.py build -- cargo test -p qcore-c-gateway --lib -- depth_guard deep_unit_ast deep_ast_transports` | 0 | 19 passed, 1 ignored (an existing measurement) |
| `gate_slot.py build -- cargo test -p qcore-c-gateway --test cg16_index_extents --test deep_unit_ast --test bounds_body_evidence --test chunkio_meta_len_bounds --test quant_index_checks` | 0 | 43 passed |
| `gate_slot.py build -- cargo test -p quirin-source-analysis --test loop_owner_typed_route --test loop_owner_instance_flow --test loop_owner_property_keys` | 0 | 49 passed |
| `cargo clippy -p qcore-c-gateway --all-targets --locked -- -D warnings` | 0 | |
| `cargo clippy -p qcore-c-gateway --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | 0 | |
| `llp64_fixture_scan.py --stdin` (changed crate files) | 0 | 0 counted |
| `gate_slot.py lean -- check_lean_audits.py` | 0 | 668 Lean audits passed |
| scoped gate `gate_scope.py --base 24d4db098` (head `0e5ddc992`, mode full: the diff reaches qcore-c-gateway) | 0 | 8 steps passed: submodules 0, fmt 0, clippy 0, lean 0 (1 audit), python 0 (933 tests), rust-suite 0 (777 units, 823 summaries, 11,260 passed, 0 failed, 25 ignored, 152 filtered; 2,877 s), both reevaluation probes 0; worktree `private/gate/gate.json` |
