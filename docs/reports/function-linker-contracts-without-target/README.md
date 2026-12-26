# FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET: linked units state their target and their link facts

Base `6812d2c8d`. Two changes to the function linker:

1. A linked component is analysed with the contract declarations of its units'
   own target. It used the loaded contracts, which belong to no target.
2. A correct cross-unit call links again. Every one was refused, because
   extraction left the data that rule 40's check needs empty.

## The defects

- **Declarations.** Where a function has a default and a Windows declaration,
  the link stage used the default for a Windows component. The summary handed
  to callers was inferred the same way, and the join with the Stage 1 verdict
  does not cover it.
- **Link standing.** `config_id` was the compile-task digest, which contains
  the file name, so two files never agreed. `defined_signature` and
  `caller_expectations` were never filled. For the two files
  `int helper(int x) { return x + 1; }` and
  `int caller(int y) { return helper(y); }` the base gives
  `RefusedConfigMismatch`, from source files and through a compile database.
- **Order of the check.** The standing was checked after the link plan was
  built, and only for a callee with a summary. A refused call still joined two
  units into one recursion component, whose bodies are analysed together.

## The rule

Rule 110 clause (6) is the authority.

**Target.** The manifest states the unit's target. A component reads the
declarations of the one target its units share. If that is unknown, or the
units differ, a function with a platform declaration has no contract. Contract
digests, the task digests of both routes and the component cache key include
the target.

**What must agree between two units.** `LinkUnitFacts`
(`fragment_link_facts.rs`) states the link configuration:

| Part | Why |
|---|---|
| target | sizes, alignment, calling convention |
| dialect | `__STDC_VERSION__`, `__STRICT_ANSI__`, keywords |
| ABI and architecture options, PIC, PIE, sanitizers, optimization group | each changes the ABI or a predefined macro, on which a header may branch |
| final state of every `-D` and `-U` | any macro may select a member or a prototype |

Left out: warnings, `-g`, section flags and strict aliasing, which change no
predefined macro (a test asks Clang), and include paths, because each
directory of a project has its own. What an include path changes shows in the
compared types and record layouts, as in rule 40. The match over options is
exhaustive, so a new one does not compile until it is classified.

Rule 40 asks for no equal configuration, because its artifact shows that one
executable links both units. This route has no such artifact, so the condition
is an addition; rule 40's type conditions all apply. `compile_task_sha256`
stays each unit's identity and is still used for reuse.

**Types.** Clang's AST of the unit gives declarations, linkage, attributes and
what each call names. Canonical types come from the probe rule 40 uses
(`link_call_type.rs`), and record layouts from Clang's layout dump. What Clang
does not give is left empty, and the call is refused.

New refusals: target mismatch, duplicate external definition, binding (weak,
inline, renamed, aliased, hidden), and record layout.

## Verdicts that move

| Input | Row | Base | Now |
|---|---|---|---|
| two-file example, source files | `caller` | Unknown (refused) | Safe |
| two-file example, compile database | `caller` | Unknown (refused) | Unknown (admitted) |

The second row stays because of rule 110's floor (`relink_never_promotes`):
Stage 1 saw a call to a function without a contract. The floor is unchanged.
So on a compile database, which is every real run, an admitted import cannot
yet improve a row.

Fluent Bit `1a9b0d532`, eight units (`flb_sds`, `flb_kv`, `flb_slist`,
`flb_hash_table`, `flb_uri`, `flb_utils`, `flb_env`, `out_null/null.c`), 115
functions, extracted and linked by base and card without a contract manifest,
with a stated map of 84 homes and without one: **no row moves** (6 Safe, 109
Unknown each time). Of 40 premised cross-unit calls, 38 are admitted. The two
refused are in `null.c`: `src/` is compiled with `-DFLB_CORE=1` and
`-DFLB_DUMP_STACKTRACE=1`, the plugin is not. No other measurement of the
corpus was made, and `current --function-linker` was not run on it.

**Cost.** Extraction of the eight units took 132.7 s against 103.3 s (debug
build, one job, one run each); peak memory was equal.

## Controls

`crates/qcore-c-gateway/tests/fragment_link_target.rs` (16 tests, verdict lock
of 40 cases); a test in `crates/qcore-audit/tests/link_audit_cli.rs`, which
runs the example both ways through the commands; and one in `link_audit.rs`
for the compatibility worker, which drops options it does not know.

- Default and Windows declarations of one function differ, in both directions:
  the caller's verdict follows the target, through the callee's summary.
- Mixed and unknown targets; stored manifests and cached components.
- Linked: the plain pair, a typedef, an equal record, a record opaque in the
  caller, neutral options, `-DA` beside `-DA=1`.
- Refused: different signature or return type, static (also by an earlier
  declaration), missing home, duplicate and alias definitions, different
  target, macro, `-U`, PIC, optimization group, dialect, no prototype, weak,
  renamed, hidden, inline, record layout, a callee hidden by a parameter, and
  a refused call inside a cross-unit recursion.

**Mutations.** 21 single changes, each reverted
([log](evidence/mutations.log)); every one fails a control. The first is the
base's own reading of the contracts.

One existing lock case is re-pinned:
`link_standing_refuses_signature_mismatch_fail_closed` in
`fragment_function_link_context`. Its verdict is unchanged; the refusal text
prints the two new signature fields.

## Lean

`QCore.FragmentLinkStanding` (13 theorems, one new audit):
`enforced_admission_iff` states the admission exactly;
`a_failed_condition_refuses`, `different_targets_refuse`,
`enforced_admission_is_no_weaker` (nothing the earlier four conditions refuse
is admitted), `an_admitted_import_reads_the_callers_declarations`,
`an_unknown_target_reads_no_varied_declaration`,
`a_known_component_target_is_each_units`, `an_admitted_import_keeps_the_floor`.
Three vector tables (45 rows) bind the model to the Rust functions.

## Shared edits

- `function_fragment.rs`: field `link_unit` on `UnitFragmentManifest`,
  `FRAGMENT_SCHEMA_VERSION` 16, `for_target`,
  `extract_prepared_unit_with_facts`, a link argument to
  `extract_source_with_identity`.
- `function_linker.rs`: `PlannedFunction::target`, `LinkPlan::with_context`
  and its `link_refusals`, the standing check moved from the component audit
  into the plan, cache key, `audit_single_component` arguments.
- `fragment_link_standing.rs`: `attributes` and `records` on the signature,
  `binding` on the export, four refusals, `check_linked_call`.
- `link_call_type.rs` (`read_prototypes`), `deep_unit_ast.rs`
  (`for_each_declaration`), `legacy_c.rs` (`unit_target`), `link_audit.rs` and
  `current_route.rs` (target in the task digest, manifest literals).

## Limits

- The premise is still a stated map. Rule 40's conditions on the executable
  are not checked; that is what remains of `LINKER-LINK-STANDING`.
- A record reached only through a member pointer is compared by tag
  (`LINK-STANDING-INDIRECT-RECORD-IDENTITY`). Enumeration constants are not
  compared.
- A duplicate in a unit that was not extracted cannot be seen.
- A source file given without a compile command is read without include paths;
  if Clang cannot read it, its calls are refused.
- The link stage re-analyses tokens as C11 whatever the unit's dialect, as
  before (`FRAGMENT-RELINK-DIALECT`).

## Relation to the partial-link modules on `origin/main` (`627f299ac`)

Read, not merged: `fragment_partial_link.rs` compares three strings for
equality, `target`, `signature` and `layout_sha256`. `627f299ac` fills them
for `link-audit --partial-link` (`cross_module_link_cli.rs`):

| String | Filled from | Should be |
|---|---|---|
| `target` | the unit's **dialect** | `link_unit.target` |
| `signature` | the signature's display text, empty when unread | also `attributes`; no entry when unread |
| `layout_sha256` | `config_id`, or the dialect without an export | the record layouts; `config_id` as its own field |

After a merge `config_id` holds the target, dialect, options and macros, so
those differences do refuse there, under the name `layout-sha256-mismatch`.
Record layouts and attributes are in none of the three strings.

It sets `discharges_obligation` to false always, so a wrong match shows as
`Resolved`, never as `Safe`. Before that is changed, these disagreements of the
two decisions must be closed:

| Fact | This card | `fragment_partial_link.rs` | Effect there |
|---|---|---|---|
| target | `link_unit.target`, `None` agrees with nothing when standing is enforced | plain equality; two empty strings match | **accepts more** |
| signature | `None` (type unread) refuses | two empty strings match | **accepts more** |
| link configuration (dialect, options, macros) | must agree | no own field; compared as `layout_sha256` | same, but two unknown ones (empty) match: **accepts more** |
| record layouts, attributes | must agree | not in any string | **accepts more** |
| hidden visibility | refused | not checked by `merge`, and always written `Default` | **accepts more** |
| inline, asm label | refused (`binding`) | no such binding; such a definition is written `External` | **accepts more** |
| static function of the same name in a third unit | ignored | an `Internal` definition refuses the name everywhere | refuses more |

So that wiring should:

- emit an obligation or definition only from data that is present, never an
  empty string for an unread target or signature;
- write one signature string from return type, parameters, variadic mark and
  `attributes`;
- carry `config_id()` as a field of its own;
- refuse a definition with a `binding` reason or hidden visibility, and leave
  static functions out of `defined`;
- compare layouts per record, as `differing_record` does, since one digest
  cannot express an opaque side.

`target` is the triple as spelled in both; two spellings of one target refuse.
`cross_module_place.rs` has its own `layout_sha256`, over a structured record
that includes the target. `RecordLayout::Complete` hashes Clang's layout text,
so the two digests are never equal and must not be compared with each other.
`cross_module_place.rs` refuses an empty target, as this card does.
`cross_module_use_summary.rs` and `cross_module_pointer_link.rs` compare none
of the three.

`function_linker_target.rs` on main carries this card's name: a target profile
(triple, data layout digest, pointer and `long` widths, ABI tag) and its
unification. Nothing outside its own file uses it. Extraction does not fill a
profile, and the link stage on main still analyses with the loaded contracts,
so both defects above remain there. Its unification agrees with
`component_target` on known, mixed and unknown targets. The widths follow from
the triple except under an ABI option, which this card compares in the
configuration.

`link-audit --link-resolution` on main takes homes from the
`quirin-link-resolution/1` artifact by its `decision` only. It re-checks no
digest and no linked configuration, so rule 40's executable conditions remain
open (`LINKER-LINK-STANDING`).

A merge needs one edit that git does not report: `sample_manifest` in the
tests of `cross_module_link_cli.rs` builds a `UnitFragmentManifest` and needs
`link_unit: Default::default()`. Text conflicts: the module list in `lib.rs`,
and `proof/QCore.lean`, which is generated.

## Gate

Scoped gate on `ca2c28a75` ([gate.json](evidence/gate.json)), exit 1 for one
test the base also fails:

| Step | Result |
|---|---|
| fmt, Clippy | exit 0 |
| Lean | exit 0: 737 audits; a separate whole run also passed 737 |
| Python suite | exit 0: 939 run |
| Rust suite | exit 101: 12,561 passed, 1 failed, 27 ignored |
| Reevaluation probes | exit 0 |
| Clippy for `x86_64-pc-windows-msvc`, two changed crates | exit 0 |
| LLP64 fixture scan | exit 0: 0 counted |

The failing test is `every_static_a_build_could_read_is_classified`: the test
helper static `NEXT_DIR` in `function_fragment.rs` is not in its list. The
static came with `b5922dd80`, and at the base the list does not name it either
(read, not run there). It is left for the integrator, since `legacy_cfg_reuse.rs`
is not this card's. The commit after `ca2c28a75` changes records only.
