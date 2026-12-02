# RELATIONAL-INIT-DECLARATOR

USER DECISION 2026-12-01: launch the ATS2-review first-wave cards. Source:
[the supplied review](../../reviews/ats2-composable-contracts-2026-12-01/README.md),
§1, acceptance case 2. Base `af33ab17f` (r108) plus the review records
`b19d4e728`. Probe `8fbc29984`, prediction [PREDICTION.md](PREDICTION.md)
`c747d8cef`, semantic commit `12e7ae4fc` (measured tip).

## 1. The claim, checked

The review's table was confirmed at the base: with `rp_take` (consumed on 0,
owned otherwise) the direct test `if (rp_take(p) != 0) q_free(p);` and the
assignment form `int rc; rc = rp_take(p); if (rc != 0) q_free(p);` were
`Safe`, and `int rc = rp_take(p); if (rc != 0) q_free(p);` refused
`relational-untested`. Rule 11r(2)'s stored-return rewrite
(`legacy_relational_post.rs`) required `NAME` to start a statement, so a
type specifier before it prevented the match.

The matrix entry `CG23-DISPOSITION-TEST-POSITIONS` lists "`int rc = f(...);
if (rc ...)`" among its refused positions. That item was still current: no
later card had discharged it. Its other positions (loops, connectives,
`switch`, later tests) remain open.

## 2. Probe (base, `8fbc29984`)

`crates/qcore-c-gateway/tests/relational_postconditions.rs`
(`THREE_SPELLINGS`, `NEAR_MISSES`) pinned the following:

* three test shapes (`!= 0` freeing on the owned edge, `== 0` returning on
  the consumed edge, and `== 0` freeing on the consumed edge, which is an
  `Unsafe` violation candidate). In each, the direct and assignment
  spellings read alike and the declaration refused `relational-untested`;
* ten near misses refusing `relational-untested`:
  * a reassigned result (`rc = 0;` between, and `if ((rc = 1) != 0)`);
  * a lost correlation (`int copy = rc; rc = 1; if (copy != 0)`);
  * a guard spanning both classes (`rc >= 0`, in both spellings);
  * disjoint work between the call and the test (`x = 0;`, in both
    spellings);
  * a second declarator (`int a = 0, rc = rp_take(p);`);
  * a cast (`(int)rp_take(p)`);
  * arithmetic (`rp_take(p) + 0`).

The disjoint-work case keeps its refusal in both spellings. The rewrite
admits only the next statement, so the result's generation is never carried
across other work.

**Census.** `scripts/census.py`, run lexically over the 046accf6 source,
counted 2,089 initialized declarations tested by the next `if`. None calls one
of the 15 callees with a declared disposition. 22 call an `int` helper whose
every return is a literal; these are candidates for 11r(4). On the base run
the opt-in current route has 11 `relational-untested` leaves and none is a
declaration. They are:

* `ctr_mpack_consume_string_or_nil_tag` ×5, assigned and then tested under
  `&&`;
* `add_item_to_array` ×3, returned;
* the librdkafka compressors ×3, assigned inside a `switch`.

The fluent-bit-system route has none.

## 3. Change (`12e7ae4fc`)

The rule is **11r, amended in place as (10)**, so reserved id 130 was not
used. Its text is `docs/agents/rules/11r.md`, "Amendment
(RELATIONAL-INIT-DECLARATOR …)".

How the new module (`crates/qcore-c-gateway/src/legacy_relational_init.rs`)
works:

* It splits `T NAME = f(ARGS); if (…)` into `T NAME ; NAME = f(ARGS); if
  (…)`. The added `;` takes `NAME`'s line, so the stream's lines stay
  non-decreasing.
* It splits only when rule 11r(2)'s own per-site matcher (`rewrite_at`,
  factored out of `stored_returns_with` unchanged) rewrites that statement
  pair. The result is therefore literally the assignment form's rewrite: the
  call is evaluated once, and every per-exit fact, premise and refusal is the
  assignment form's.
* Admitted forms:
  * a statement boundary (`;`, `{` or `}`) before the declaration;
  * specifiers drawn only from `int`, `long`, `signed` and `const`, with at
    least one type specifier;
  * one plain declarator;
  * the call as the whole initializer.
* Everything else keeps the refusal:
  * a second declarator;
  * a pointer declarator;
  * a cast, arithmetic or a comma expression around the call;
  * a storage class or `volatile`;
  * `unsigned`, `char` or `short`;
  * a typedef name;
  * a `for` clause, or a test that is not the next statement.

**Narrower than the brief's wording, on purpose (fail-closed).** The brief
admits any single declarator. The type is restricted because the rewritten
test reads the value the object holds. Only a signed type at least as wide as
`int` holds every `int` result unchanged (`unsigned rc` changes `rc < 0`, and
`char rc` changes `rc != 0`). A typedef name could be either, and this
lexical route cannot see through it.

The hook points are all in rule 11r's own adapter
`legacy_relational_post.rs`:

* the `mod declarator` declaration;
* `tested_stored_returns`, which splits first and then rewrites;
* the extraction of `rewrite_at`.

Rule 12m's hand-off rewrite is not changed.

**Lean.** `proof/QCore/RelationalInitDeclarator.lean`, audited by
`proof/AuditRelationalInitDeclarator.lean`. It models a statement language
whose calls are traced:

* `declaration_is_assignment` and `split_program_equivalent`: the same final
  store and trace on every branch, for any surrounding program;
* `call_evaluated_once`;
* `the_object_holds_the_returned_value`;
* `admitted_type_preserves_int`;
* `unsigned_reading_is_unsound` and `char_reading_is_unsound`, the reasons
  those types are excluded;
* `type_vectors_hold`, bound row for row by the Rust unit test
  `the_type_vectors_match_the_lean_table`.

There are no placeholders and no project axioms.

**Tests.**

* The probe test is now `an_initialized_declaration_tested_next_reads_as_the_assignment`.
  For each of the three shapes the declaration has the assignment form's
  status and diagnostics. `const int`, `long`, and a later line are `Safe`.
  `unsigned`, `char` and a typedef name refuse. Every near miss still
  refuses.
* `the_same_call_without_a_test_is_not_safe` now uses an untested
  declaration, since its old row is the subject of this card.
* There are unit tests in both modules.

## 4. Measurement

Each side ran from its own `git archive` tree and release binary, over
`private/fb-046accf6`, driven by `scripts/run.sh` (build, then both routes
through `gate_slot.py`) and `scripts/current.sh` (the opt-in current rerun).
The scripts used:

* opt-in current: CFL-SDS-PRINTF-SLOT-MOVE-FORMS' `opt-in-current.sh`. The
  first attempt with FB-RETRY-OR6-ELEMENT-IDENTITY's copy refused ("no
  provider is selected") on both sides, because `opt_in_providers.py` has
  moved under `archive/`. That attempt is discarded.
* fluent-bit-system: FB-RETRY-OR6-ELEMENT-IDENTITY's `system.sh`.

| route | base Safe / Pending / Unknown / Unsafe | tip | moved rows | rows with changed leaves |
|---|---|---|---|---|
| opt-in current | 1,217 / 2 / 3,578 / 7 | 1,217 / 2 / 3,578 / 7 | 0 | 0 |
| fluent-bit-system | 120 / 0 / 324 / 4 | 120 / 0 / 324 / 4 | 0 | 0 |

The prediction (`none` on both routes) held. No Unknown→Safe move needs
justifying. Report SHA-256 values for opt-in current:

* base `6d57763d…88ece52`;
* tip `7155049d…a0dc4b`.

They differ only outside the rows.

Release binary SHA-256 values:

* base `9e296c00…f32b366`;
* tip `0f39fcaa…bd92a7`.

The pinned routes (`quirin-audit measure --declared`) cannot run on this
host. They were not run, and nothing is claimed for them.

## 5. Follow-ups

* **`RELATIONAL-STORED-RETURN-OBJECT-TYPE` (new).** Rule 11r(2) also has the
  type problem that (10) avoids. Two forms are affected: the stored-return
  rewrite of `NAME = f(…); if (…NAME…)`, and a written `if ((NAME = f(…))
  OP K)`. Both read the test as a test of the call's value whatever `NAME`'s
  type is. A `char` or `unsigned char` object (or a narrower typedef) given a
  disposition callee's result can select the wrong class. For example,
  `char rc; rc = rp_take(p); if (rc != 0) q_free(p);` with a return value of
  256 reads the consumed class on the false edge. That is a potential
  unsound `Safe` (a missed leak). An unsigned object can do the same: with
  classes split at 0 (`lt 0` and `ge 0`), `if (rc >= 0)` reads the `ge 0`
  class on a true edge that a negative return also takes. Whether any
  route row rests on it has not been censused. The discharge is to read `NAME`'s Clang type
  at the rewrite and admit only types that hold every `int` unchanged, with
  Lean parity.
* `CG23-DISPOSITION-TEST-POSITIONS` is amended. The initialized-declaration
  position is discharged for `int`, `long` and `signed` declarators.
  Typedef-named and hand-off (rule 12m) declarations remain, together with
  the entry's other positions.

## Increment paragraph

See `integration-amendments.json` (`increment_paragraph`).
