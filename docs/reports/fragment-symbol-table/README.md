# FRAGMENT-SYMBOL-TABLE: what each fragment defines, uses and waits for

Base `6812d2c8d`. Card 2 of the [fragment-linking plan](../../plans/fragment-linking/README.md).
Every `.qc` fragment and unit manifest now lists its defined symbols, its
undefined symbols and each use site. `link-audit` reports what stays undefined
after the link. No verdict reads any of this and none moves.

## What a fragment lists

| Kind | Defined | Undefined |
|---|---|---|
| Function | the fragment's own body | a function it calls or takes the address of |
| Global | a block-scope `static` | a file-scope object it uses |
| Record field | a store to the field | a field it reads, or stores only in part |
| Callback slot | a store to the slot | a function pointer in a field or global, called or read |

- **A field is a place in a type, never one object.** `struct T.a` stands for
  that field of every `struct T`. A store through one pointer does not remove a
  read through another from the undefined list.
- **A use site** has its line in the analysed text and in the source, column,
  access (call, read, write, both, address) and operand (callee, argument n, …).
- **What waits there** is one of three values:
  - named obligations, when a diagnostic of the typed audit quotes the symbol
    and only one site can be meant;
  - nothing, when the typed audit is Safe with no source observations;
  - unattributed, in every other case. These are counted.
- **Binding:** internal, external, weak, common, inline-only, supplied by the
  compiler, external-or-common, or not shown.
- The unit manifest adds file-scope definitions, uses in initialisers, and the
  uses of header inline functions the unit reaches but has no fragment for.

The source is Clang's JSON AST of the whole unit, not tokens.

## What is marked open

A table is complete for a kind only if no mark affects that kind.

| Mark | Kinds it opens |
|---|---|
| Unit not read, preprocessor text or macro, inline or file-scope assembly, array bound that is not constant, attribute not known to be harmless, unsupported node | all |
| Computed call | function, callback slot |
| Dereference with no named place | global, record field, callback slot |
| Union, record or function-pointer cast, whole-record copy or zero-fill, `offsetof`, record without a name | record field, callback slot |

A unit Clang rejects keeps the callee names from tokens and is open for all
kinds. A unit that does not preprocess has no fragments; its manifest is open.

## What `link-audit` reports

The new report field `undefined_symbols` is computed after the verdicts. It has
the symbols with a reason each, the linked functions, the site counts, the open
marks, and per kind whether the list is complete. A function leaves the list
only with a link premise, a strong external definition in the stated home, and
rule 40's link standing for each caller. An equal name in another unit is shown
in `same_name_in` and links nothing. No rule links globals or fields across
units yet, so they stay listed.

## Cost and content on Fluent Bit

Eight units of `1a9b0d532` with `cycle19-resource-contracts.json`: `flb_sds`,
`flb_kv`, `flb_mem`, `flb_upstream`, `flb_config_map`, `flb_input_chunk`,
`out_http/http`, `in_tail/tail`. 162 fragments; `flb_mem.c` has none.

| Measure | Base | Card | Change |
|---|---|---|---|
| Fragment objects, bytes | 764,674 | 885,466 | +16% |
| Unit manifests, bytes | 72,200 | 232,371 | 3.2 times |
| Extraction, wall seconds (median of 3, 4 jobs) | 29.16 | 29.74 | +2% |
| Extraction, CPU seconds (median of 3) | 52.03 | 54.32 | +4% |

The added time is one more Clang launch per unit and the walk of its AST. The
runs alternated on a shared host.

- **Verdicts:** the `link-audit` reports of the base and card binaries are equal
  once `undefined_symbols` is removed and `units` is sorted by label (units come
  in manifest-digest order, and digests change), in three runs each. The 162 rows are 59 Safe,
  2 Pending, 99 Unknown and 2 provisional Unsafe in both.
- **Undefined after the link:** 529 symbols, none linked (no premise was given).
  326 are fields, 201 functions, 2 globals.
- **Sites:** 4,843, including header inline bodies. 144 name an obligation, 298
  wait for nothing, 4,401 are unattributed.
- **Complete tables**, of 162: function 162, global 116, record field 41,
  callback slot 41. Pointer casts, `offsetof` (list macros) and plain
  dereferences are the usual causes.
- **Cross-check:** every callee name the token reader finds is in the new
  table, except `__builtin_offsetof` (35 times), which is not a function and is
  marked `offsetof`.

## Digests and cache

The table is inside the fragment, so the fragment id covers it, and through
that the component cache key. The manifest id covers its copies and the unit
data. `FRAGMENT_SCHEMA_VERSION` is 16; stored fragments of version 15 are
refused and must be extracted again.

## Controls

`crates/qcore-c-gateway/tests/fragment_symbol_table.rs`: a positive and a
negative control per symbol kind and per open cause, the bindings, attribution,
the link reasons, digests and the cache key, and one test that links the same
units with and without their tables and compares the whole report.
`link_audit_cli.rs` checks the field through the command.
[`mutations.py`](mutations.py) breaks each check: [log](mutations.log).

43 mutations: 39 were caught at once. Four survived (whole-record values, an
unused directive in two places, a slot through a function typedef); controls
were added and all four are now caught. The baseline is green afterwards.

No Lean module: the plan asks for Lean from card 3 on, and no rule or verdict
changes here.

## Against the partial-link types on main

`origin/main` at `c5aa8d296` adds `fragment_partial_link.rs`, which nothing
calls yet. Compared by reading; no adapter was written or run.

| Its field | From this card |
|---|---|
| `DefinedFunctionSymbol.symbol`, `home_unit` | direct: a function in `UnitSymbols::defined`, and the manifest's unit label |
| `binding` | `Internal`, `External`, `Weak`, `Common` map one to one. `InlineOnly`, `Compiler` and `NotShown` (alias) have no counterpart: do not pass them as definitions |
| `WaitingObligation.symbol` | direct, for an undefined function whose site has `Waits::Obligations` |
| `obligation_id` | partly: an index into this fragment's list of diagnostic texts. It needs the fragment id in front, and the text is not a stable name |
| `state` | `Undefined` at the start; `link-audit`'s reasons are not its refusal strings |
| `FragmentRow.qualified_name` | direct |

What these tables cannot supply:

- `target`, `signature` and `layout_sha256` on both sides. Target and signature
  are the parallel card's part; no fragment records a layout digest.
- `visibility`: Clang's AST does not show `-fvisibility`.
- `summary_digest` and `discharges_obligation`: these are decided at the link.
- **`FragmentRow.base_verdict`.** The engine publishes Safe when this is Safe and
  every listed obligation is discharged, so it must be the verdict of all that
  does not wait. The typed audit has one verdict for the whole row. That verdict
  is usable but promotes nothing; an unattributed site must never be read as "no
  obligation".

Two cautions for the adapter. An internal definition passed in `defined`
refuses that name for every unit, so pass only definitions other units can see.
And its symbols are plain strings for functions only: globals, fields and
callback slots, `link_name` and the open marks have no place there. A fragment
open for functions must not count as a complete list.

## Limits

- **Most sites are unattributed.** The typed audit names a symbol in few
  diagnostics. The plain `extract FILE.c` route has no typed audit, so there
  every site is unattributed.
- Obligations are those of extraction, not of the link-stage re-analysis.
- One preprocessing configuration is read: the one the unit is compiled with.
- Clang's AST does not show `-fcommon` or `-fvisibility`. A tentative definition
  is `external_or_common`; visibility is not recorded. An alias has binding
  `not_shown`.
- Clang's JSON omits the bound of a variable-length array, so such a body is
  open for every kind.
- The table does not record which Clang read it.
- Report rows are grouped by symbol name; two record types with one tag in two
  units share a row. Card 4 gives them identities.

## Findings, not changed here

- The linker's `detect_linkage` reads only the definition's own header. A
  function first declared `static` and then defined without it is exported as
  External. The new table reads all declarations and says internal.

## Files changed

New: `fragment_symbols.rs` (types, attribution), `fragment_symbol_reader.rs`
(AST reader), `fragment_symbol_link.rs` (report), the test suite and its lock,
and `examples/fragment_symbol_dump.rs`, all in `crates/qcore-c-gateway`.

Shared: `function_fragment.rs`, `function_linker.rs` and `lib.rs` of the
gateway; `link_audit.rs`, `current_route.rs` and `tests/link_audit_cli.rs` of
`qcore-audit`.

## Files likely to conflict

`function_fragment.rs` (schema version, manifest fields) and `function_linker.rs`
with FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET.

## Gate

Before the gate: the new suite 18 passed, natively and with Clang targeting
`x86_64-pc-windows-msvc` (a simulation on Linux, not a Windows run); the LLP64
scan 0 counted; Clippy for the Windows target exit 0; `apply_amendments.py
--check` exit 0.

The scoped card gate ran on `0c365b428` and is **red**. Submodules, fmt, Clippy,
Python (939 tests) and both probes exit 0. The Rust suite exits 101: 12,563
passed, 2 failed, 27 ignored.

- `every_gateway_entry_point_admits_the_switch`: this card's
  `fragment_symbol_dump` example did not refuse a rule-switch list. Fixed after
  that run; the test, fmt and Clippy were run again, the whole gate was not.
- `every_static_a_build_could_read_is_classified`: `NEXT_DIR`, a test-only static
  in `function_fragment.rs`, is not in the list of `legacy_cfg_reuse.rs`. The
  static and its absence from the list are both in the base. Not changed here;
  the full gate stays red until it is listed as `Class::Test`.
