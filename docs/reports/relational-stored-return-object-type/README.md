# RELATIONAL-STORED-RETURN-OBJECT-TYPE

USER DECISION 2026-12-02: "land them as r124–r128, clean up after, and launch
it". Registered by
[RELATIONAL-INIT-DECLARATOR](../relational-init-declarator/README.md) (§5).
Base main `e55dddef3` (r114) merged with RELATIONAL-INIT-DECLARATOR's tip
`4e3f92c61` (merge `611911b7b`; only the generated `docs/reports/README.md`
conflicted, resolved by `scripts/build_docs_index.py`). Probe `b1e59e9bc`,
prediction [PREDICTION.md](PREDICTION.md) `906f5574d`, semantic commit
`5a7ec9caa` (measured tip).

## 1. Probe: main gives a false `Safe`

`crates/qcore-c-gateway/tests/relational_postconditions.rs`
(`OBJECT_TYPES` × `OBJECT_TESTS` × three forms, each object spelled
directly and through a typedef: 198 real-Clang rows) pinned the merged base.
The tests are `rp_take` (`eq 0` consumed / `ne 0` owned) with `if (X != 0)
q_free(p);`, and `rp_release_on_error` (`lt 0` released / `ge 0` owned) with
`if (X < 0) return; q_free(p);` and `if (X >= 0) q_free(p);`.

* **Stored** (`T rc; rc = f(p); if (…rc…)`) and **written** (`T rc; if ((rc
  = f(p)) …)`): `Safe` on all 132 rows, for every one of `char`, `signed
  char`, `unsigned char`, `short`, `unsigned short`, `unsigned`, `_Bool`,
  `long long`, `int`, `long`, `signed`, directly and through a typedef.
* **Declared** (`T rc = f(p); …`): `Safe` only for `int`, `long`, `signed`,
  `long long` spelled directly; every other row refuses `relational-untested`
  (rule 11r(10)'s lexical check).

**The false `Safe` rows**, where the converted value selects the other class
(every one on both spellings and through a typedef):

| object | test | returned value | stored | the analyser reads | C does |
|---|---|---|---|---|---|
| `char`, `signed char`, `unsigned char` | `rp_take`, `!= 0` | 256 | 0 | consumed (false edge) | leaks `p` |
| `short`, `unsigned short` | `rp_take`, `!= 0` | 65536 | 0 | consumed | leaks `p` |
| `signed char`, `short` (and plain `char` where signed) | `rp_release_on_error`, `< 0` / `>= 0` | -256 / -65536 | 0 | owned, freed | frees a released `p` |
| `unsigned char`, `unsigned short`, `unsigned` | `rp_release_on_error`, `< 0` / `>= 0` | -1 | 255 … `UINT_MAX` | owned, freed | frees a released `p` |
| `_Bool` | `rp_release_on_error`, `< 0` / `>= 0` | -1 | 1 | owned, freed | frees a released `p` |

`unsigned` and `_Bool` with `rp_take` (`!= 0`) happen to preserve the class
(nonzero stays nonzero); they are refused anyway, since the predicate is on
types, not on a test. These are synthetic test contracts; nothing here is a
finding about any library.

**Census.** No route row rests on a non-admitted object. The lexical census
(`scripts/census.py`, [census.json](census.json), sites of both assignment
spellings over the 046accf6 source) found 43 stored sites of the 15 declared
disposition callees, every object declared `int`, and 1,711 sites of rule
11r(4) literal-helper candidates: 1,682 with an `int` object; `int64_t` ×7,
`ssize_t`, `nghttp2_ssize` ×2 and `int32` (signed, at least as wide as
`int`); the rest are name collisions with another unit's non-`int` function
(`char *`, `const char *`, `WCHAR *`, `struct cfl_array *`, `double`), and
three unresolved spellings are `int` on inspection. Measured at the tip, no
route leaf carries the new refusal (§4), which is the exact census of rows
whose `Safe` depended on a non-admitted type: none.

## 2. Change (`5a7ec9caa`)

**Rule 11r, amended in place as (11)**; reserved id 133 was not used. Text:
`docs/agents/rules/11r.md`, "Amendment (RELATIONAL-STORED-RETURN-OBJECT-TYPE
…)".

* **The shared predicate** `crates/qcore-c-gateway/src/relational_object_type.rs`
  (`holds_every_value`, `integer_type`, `specified_type`, `spellings_hold`).
  An integer type is a signedness and a conversion rank (`signed char` 1 …
  `long long` 5, `__int128` 6), read from Clang's canonical spelling through
  `CTypeId`. Admitted: a signed return into a signed object of rank at least
  the return's, or an unsigned return into the very same unsigned type.
  Refused: everything else, including plain `char` (signedness is the
  target's), `_Bool`, enumerations, floating, pointer, `volatile` and
  `_Atomic` objects. Ranks, not widths, decide, so the answer is the same on
  LP64 and LLP64.
* **The Clang reading** `crates/qcore-c-gateway/src/legacy_relational_object_type.rs`
  (`refusal`, `Parser::stored_object_refusal`). At rule 11r's `if` plan, when
  the test is `(NAME = f(…))`, the function's AST (the parser's own
  `StatementIndex`) is searched at the call's line. It looks for each
  assignment `NAME = f(…)` whose right operand is the call through
  parentheses and implicit conversions only, and for each declaration of
  `NAME` the call initializes. The object type is the left operand's or the
  declaration's, the return type the call's, both `desugaredQualType`, so a
  typedef counts only through its resolved type. The test is admitted only
  when at least one store is found and every one is admitted. Otherwise the
  plan is `relational-untested`, naming both types: "call to `f` is tested
  through `rc` of type `q_obj_t` (`unsigned char`), which does not hold every
  value of its return type `int` unchanged". All three forms reach this check,
  since the written form, (2)'s rewrite and (10)'s split all end as `(NAME =
  f(…))`.
* **Rule 11r(10)'s declaration check** (`legacy_relational_init.rs::admitted_type`)
  now asks the same predicate: the scanned specifiers (still only `const`,
  `int`, `long`, `signed`) go through `specified_type`, then
  `holds_every_value(INT, ·)`. Its outputs on RELATIONAL-INIT-DECLARATOR's
  vectors are unchanged (that card's Rust test still passes row for row).

**Narrower than the brief, on purpose (fail-closed).** The brief admits a
wider unsigned object for an unsigned return. That object keeps every value,
but the test converts a negative constant into the object's type. Against
`unsigned int`, `rc == -1` compares with `UINT_MAX`; against `unsigned long
long`, it compares with `ULLONG_MAX`. So the stored test and the direct test
differ (`wider_unsigned_is_unsound`). Only the identical unsigned type is
admitted. Every disposition the loader admits returns `i32`, so this binds
only where a C prototype's return differs from its contract's.

**Hook points** (all in rule 11r's own adapter):

* `legacy_relational_post.rs`:
  * the `mod object_type` declaration beside `mod declarator`;
  * one `if let … return Err(refusal)` at the top of `relational_edges`.
* `lib.rs`: the `mod relational_object_type` declaration.
* `legacy_relational_init.rs`: the body of `admitted_type`.

Rule 12m's hand-off reading shares the stored-return rewrite and is
unchanged. It is a follow-up (§5).

**Lean.** `proof/QCore/RelationalStoredReturnObjectType.lean`, audited by
`proof/AuditRelationalStoredReturnObjectType.lean`. A data model is any
width-per-rank function, nondecreasing and positive (`lp64` and `llp64` are
instances). Conversion is modular, and a test compares against the constant
after C's usual arithmetic conversions.

* `admitted_conversion_preserves_value`, `admitted_test_agrees` and
  `admitted_class_preserved`: on every model, an admitted pair stores every
  return value unchanged, and every constant test of the stored value decides
  as the test of the returned value.
* `refused_int_objects_have_counterexamples`: on both models, `signed char`,
  `unsigned char`, `short`, `unsigned short`, `unsigned int`, `unsigned long`
  and `unsigned long long` each have an `int` value and a test that decides
  otherwise.
* `bool_reading_is_unsound` and `wider_unsigned_is_unsound`.
* `object_vectors_hold`, bound row for row to
  `relational_object_type::tests::the_object_vectors_match_the_lean_table`
  (26 rows).
* `declaration_check_is_shared`: on RELATIONAL-INIT-DECLARATOR's 15
  specifier vectors, the declaration check is the shared predicate.

There are no placeholders and no project axioms.

**Tests.**

* `a_stored_return_is_read_only_through_an_object_holding_every_int`
  replaces the probe, over the same 198 rows. Stored and written forms are
  `Safe` exactly for `int`, `long`, `signed` and `long long`, directly or
  through a typedef. Every other row refuses `relational-untested`, with a
  leaf naming the type and `return type `int``.
* `an_admitted_object_keeps_the_assignment_forms_reading`: through admitted
  objects, a reassigned store, a spanning guard and a test of another object
  still refuse. A typedef of `long long` and a written `long` still find the
  violation candidate (`Unsafe`).
* There are unit tests in both new modules.

**Model independence.** The fixtures include nothing. `char` is 8 bits,
`short` 16, `int` and `unsigned` 32 and `long long` 64 on both models. Plain
`long` appears only as a local object (32 bits on LLP64, 64 on LP64). It is
signed and of rank above `int` on both, so it is admitted on both. The
LLP64 scan counts 0 hazards and lists six uncounted `long` hits, all locals
or uncontracted.

## 3. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base e55dddef3
--out private/gate-sem`, run on the semantic commit `5a7ec9caa`: exit 0, 8
steps.

* submodules: 1.
* fmt: 0.
* clippy (`--all-targets`): 0.
* Rust suite: the whole suite, since `qcore-c-gateway` is reached. 731
  units, 777 summaries; 10,661 passed, 0 failed, 25 ignored.
* both reevaluation examples: 0.
* Lean (`check_lean_audits.py`, all, since a proof root changed): 562
  audits.
* Python: 835 tests.

The gate was rerun on the report commit (`fd5d64cd7`, `private/gate-final`: exit 0, 8 steps; Rust 731 units, 10,661 passed, 0 failed, 25 ignored; Lean 562 audits; Python 835); its `gate.json` is committed beside this report ([gate.json](gate.json)). No test
failed at the base.

## 4. Measurement

Each side ran from its own `git archive` tree and release binary, over
`private/fb-046accf6`, driven by `scripts/run.sh`. It builds, then runs both
routes through `gate_slot.py`. The opt-in current route uses
CFL-SDS-PRINTF-SLOT-MOVE-FORMS' `opt-in-current.sh`; the fluent-bit-system
route uses FB-RETRY-OR6-ELEMENT-IDENTITY's `system.sh`. Totals come from
`totals.py`, moves from `moved.py`, leaf changes from `changed_rows.py`, and
the new refusal's leaves from `scripts/leaves.py`.

| route | base `e55dddef3` S / P / U / Unsafe | merged `611911b7b` | tip `5a7ec9caa` | moved rows | rows with changed leaves |
|---|---|---|---|---|---|
| opt-in current | 1,222 / 2 / 3,572 / 8 | 1,222 / 2 / 3,572 / 8 | 1,222 / 2 / 3,572 / 8 | 0 (base→tip, merged→tip) | 0 (base→merged, merged→tip, base→tip) |
| fluent-bit-system | 126 / 0 / 318 / 4 | 126 / 0 / 318 / 4 | 126 / 0 / 318 / 4 | 0 | 0 |

Every build and route exited 0.

The prediction (`none` on both routes) held. No Unknown→Safe move needs
justifying, and no Safe→Unknown move occurred: no route row rests on a
narrower, unsigned or `_Bool` object, and the Clang reading found every
admitted store it was asked about. The opt-in current route's 11
`relational-untested` leaves are the same on every side:
`ctr_mpack_consume_string_or_nil_tag` ×5, `add_item_to_array` ×3 and the
three librdkafka compressors. None is an object-type leaf.

SHA-256 of the route reports and release binaries: [sha256.txt](sha256.txt)
(raw outputs stay in `private/m/`). The reports differ only outside the rows (run metadata).

The pinned routes (`quirin-audit measure --declared`) cannot run on this
host. They were not run, and nothing is claimed for them.

## 5. Follow-ups

* `RELATIONAL-STORED-RETURN-OBJECT-TYPE` is **retired** (discharged above).
* **`HANDOFF-STORED-RETURN-OBJECT-TYPE` (new).** Rule 12m's direct-call
  reading of a hand-off declaration shares the stored-return rewrite
  (`Rewrite::HandOff`) and reads `(NAME = f(…)) OP K` in
  `legacy_handoff_direct.rs::handoff_edges` without this check. It has not
  been probed.
* RELATIONAL-INIT-DECLARATOR's amendments, which register this card's entry,
  apply at that card's landing (r126). Until then this card's
  `apply_amendments.py --check` refuses the retirement: "no registered
  follow-up has this id". With those amendments applied first, it passes
  (checked on a scratch application, then discarded).

## Increment paragraph

See `integration-amendments.json` (`increment_paragraph`).
