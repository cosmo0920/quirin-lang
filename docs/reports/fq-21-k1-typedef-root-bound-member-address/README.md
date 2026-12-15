# FQ-21: rule W44 reads a member address through a struct-alias base

Card FQ-21 (Batch F of the follow-up queue; triaged by
[FT-4](../ft-4-followup-triage/README.md), row 49, effort S, area gateway),
discharging `K1-TYPEDEF-ROOT-BOUND-MEMBER-ADDRESS`. Base `1e576b48c`; branch
`card/fq-21-k1-typedef-root-bound-member-address`; implementation commit
`77e27978a`, migration commit after the first gate (§4.1). Gateway rule **61b**, Lean module `QCore.TypedefAliasMemberAddress`.

**Increment paragraph.** **FQ-21** (base `1e576b48c`, discharges
`K1-TYPEDEF-ROOT-BOUND-MEMBER-ADDRESS`; gateway rule 61b, Lean
`QCore.TypedefAliasMemberAddress`). Rule W44's member-address arm
(`member_address`) asked only the shared declaration reader, which answers
`Opaque` for a typedef that defines its struct, so with `t_t *t` the actual
`d_len(&t->n)` was read only by the typed actual (rules 10k(3), 10n(1)), whose
never-bound premise fails as soon as another event binds the base: card K1's
probes `d_len(&t->n); k_free(t);` and an owned local `t_t *t = k_alloc(…)`
were `Unknown` while their `struct t *` spellings were `Safe`. Rule 61b reads
`& B -> F` (after rule 75's unparenthesised names) as its keyword spelling
where `B` is declared exactly once as exactly `A * B` through rule 61's
agreeing, complete, non-union struct alias, the shared reader answered `Opaque`
and `F` is a non-pointer member, only at positions that admit a read (and in
rule 12k's reclassification). Every later W44 obligation, the per-base typed
read included, is unchanged; `typed_field_access.rs` is not edited. Unit
measurement over K1's probes (rule off → on): the three bound-root address
shapes `Unknown → Safe`, a base reassigned from a live formal `Unknown → Safe`,
an owned local released before the address `Unknown → Unsafe`
(`UseAfterRelease`), each now identical in verdict and diagnostics to its
keyword spelling; every refusal (union, incomplete, pointer member,
redeclared base, consuming position, uncontracted callee) unchanged. 9 audited
theorems plus 64 `decision-vectors/1` rows; locked suite
`tests/typedef_alias_member_address.rs` (30 cases, seven of them migrated
from the unlocked K1 suite whose pins recorded this residual); two
adversarial never-Safe cases.

## 1. Check before building

`git log --oneline 1e576b48c --grep K1-TYPEDEF-ROOT-BOUND-MEMBER-ADDRESS` is
empty, and no code at the base names the follow-up. The matrix entry (recorded
by K1-CALL-ACTUAL-ACCESS) says what the triage says. The cause was read in the
code: `legacy_call_argument_access::member_address`'s `& B -> F` arm requires
`DeclaredType::RecordPointer` from `FunctionTypes::declared_type`, and the
shared classifier answers `Opaque` for `TypedefTarget::Aggregate` (a typedef
that defines its struct) and for a disagreeing pair (`None`) by design. A
forward-only `typedef struct t t_t;` already resolves to `RecordPointer`; K1's
probes all use the defining spelling. The sibling card FQ-12 (rule 61a, branch
`card/fq-12-cg10-w44-typedef-defining-base-actual`, not on this base) reads the
pointer-member read `B->F` the same way and explicitly leaves the member
address out; this card is its address counterpart and was built on the base
without merging it (§7).

## 2. What changed

| file | change |
|---|---|
| `crates/qcore-c-gateway/src/typedef_alias_member_address.rs` (new) | `AliasMemberFacts` / `admits` (six facts), `AliasRecordBases::read` (per function: formal groups and body statements spelled exactly `A * NAME`; uniqueness by the shared reader's `unique_local_names` over the formal groups written as declarations ahead of the body; a name a parenthesised formal group mentions is never read; rule 61's `struct_alias_tag`), `tag_for_member` (`addressable_field`); unit tests and the `decision-vectors/1` binding |
| `crates/qcore-c-gateway/src/legacy_call_argument_access.rs` | `alias_member_read` (exactly `& B -> F` after `unparenthesise_names` and `strip_parentheses`; the read is `member_address`'s: `B` a base and a record base, not pointer-valued); asked in `candidate_arguments` only after `recognise` refused and only where `Position::admits`, and in rule 12k's `reclassified_with_borrowed_actuals` after `recognise` refused. `recognise`'s signature is unchanged |
| `crates/qcore-c-gateway/src/legacy_c.rs` | `alias_record_bases()`, read once per function from the same token ranges as `collection_types`; the `Parser::alias_record_bases` field |
| `crates/qcore-c-gateway/src/legacy_probe_state.rs`, `tests/unit/legacy_probe_state.rs` | the new field classified `FunctionFact` |
| `crates/qcore-c-gateway/src/lib.rs` | module registration |
| `crates/qcore-c-gateway/tests/typedef_alias_member_address.rs` (new), `tests/locks/typedef_alias_member_address.verdicts.lock` (new) | K1's probes over the generic fixture contracts, verdict-locked (30 cases: 23 new, 7 migrated, §4.1) |
| `crates/qcore-c-gateway/tests/k1_call_actual_access.rs` | the seven rows that pinned this follow-up's residual removed and pointed at the locked suite (unlocked legacy suite: migrated, not edited in place); the unused `BRANCH` constant removed |
| `crates/qcore-c-gateway/tests/vectors/typedef_alias_member_address.vectors.json` (new) | 64 decision rows |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | rule 61b enrolled: `typedef-alias-member-address-released-base`, `typedef-alias-member-address-custody-position` |
| `proof/QCore/TypedefAliasMemberAddress.lean`, `proof/AuditTypedefAliasMemberAddress.lean`, `proof/QCore/Vectors/TypedefAliasMemberAddressVectors.lean` (new; generated vectors), `proof/QCore.lean` (generated) | Lean parity |
| `docs/agents/rules/61b.md` (new), `docs/agents/gateway.md`, `docs/agents/README.md` (generated) | the rule |

The `crates/*/src` change is a new reading (a precision fix), not an
extraction. The shared reader's answers are unchanged for every consumer.

## 3. Theorems (`QCore.TypedefAliasMemberAddress`, audited in `AuditTypedefAliasMemberAddress.lean`)

* `a_missing_fact_never_admits`, `every_fact_holds_when_admitted`: the decision
  is the conjunction of the six facts.
* `an_admitted_base_reads_as_its_keyword_spelling`: under an agreeing alias
  naming `t` (rule 61's `aliasHead`), the recogniser's shape for the alias
  spelling equals the shape for `struct t *` (through
  `QCore.TypedefAggregateBase.an_admitted_local_is_the_struct_pointer`).
* `the_obligation_is_the_keyword_spellings`: the base enters W44's typed-read
  bases (`Shape.bases`) exactly when the member is a non-pointer member, as for
  the keyword spelling.
* `a_member_address_is_never_pointer_valued`: the second obligation
  (`Shape.pointerBases`) never names the base.
* `a_refused_alias_keeps_the_refusal`, `an_unclassed_member_keeps_the_refusal`,
  `a_refused_reading_is_never_a_candidate`: every refused reading is
  `Shape.refused`, never a `QCore.CallArgumentAccess` candidate.
* `a_non_admitting_position_reads_no_alias`: a custody, release, excess or
  uncontracted position is given no table.
* `QCore.Vectors.TypedefAliasMemberAddressVectors.admits_vectors_hold`: the 64
  shared rows, bound to Rust by
  `typedef_alias_member_address::tests::decision_vectors_hold`.

9 module theorems plus the vectors theorem; no `sorry`, no project axiom
(`propext` only; the vectors theorem uses none).

## 4. Controls and measurement

`tests/typedef_alias_member_address.rs` runs K1's probes
(`archive/wave-48/k1-call-actual-access/probes/probes9.txt`) over
`descriptor_generic.qv` and `derived_result_generic.qv`. Each case below was
run with the rule disabled (a temporary local switch, removed before the
commit) and enabled, on the same binary; the full table is
[evidence/unit-movement.txt](evidence/unit-movement.txt).

| case (alias spelling) | rule off | rule on | keyword spelling |
|---|---|---|---|
| `d_len(&t->n); k_free(t);` (formal) | Unknown | Safe | Safe |
| `d_len(&(t)->n); k_free(t);` (formal) | Unknown | Safe | Safe |
| `t_t *t = k_alloc(…); if (!t) return 0; d_len(&(t)->n); k_free(t);` | Unknown | Safe | Safe |
| `t = u; d_len(&(t)->n);` (two formals) | Unknown | Safe | Safe |
| `k_free(t); d_len(&(t)->n);` (formal) | Unknown | Unknown (`unknown_alias:t`) | Unknown, same diagnostics |
| `t_t *t = k_alloc(…); …; k_free(t); d_len(&(t)->n);` | Unknown | **Unsafe** (`UseAfterRelease`) | Unsafe, same diagnostics |
| `d_copy(buf, buf, t->n)` (formal, and owned local) | Safe | Safe | Safe |
| `fwd_t` (forward + defining alias), owned local | Safe | Safe | — |
| union alias, incomplete alias (nested definition), pointer member `&t->name`, base redeclared in an inner scope, consuming position `d_consume(&t->n)`, uncontracted callee | Unknown | Unknown, diagnostics unchanged | — |

The one `Unsafe` is a use after release in the fixture itself (the record is
freed and its member's address is then handed to `d_len`); it is the same
diagnostic the keyword spelling gives at the base, so it is W43's validated
release reading, not a new claim of this rule. With the rule disabled the two
positive tests fail and the refusal test passes, so the rule is load-bearing
for exactly the moved cases.

Two measured facts narrowed the slice. A scalar member read `t->n` through
such a base is already `Safe` at the base (formal and owned local), so rule
61b does not read it. The `fwd_t` owned local was already `Safe` at the base
through another route and does not move; it stays as an agreeing control.

Adversarial (`adversarial_never_safe`): a released alias base's member address
at a `Borrowed` position and a caller's alias base's member address at a
consuming position, each never `Safe`.

### 4.1 Rows migrated from `tests/k1_call_actual_access.rs`

The first scoped gate (on `77e27978a`) failed exactly two tests, both in the
unlocked legacy suite `k1_call_actual_access.rs`, whose rows pinned this
follow-up's residual. Every row of its `a_root_bound_by_another_event_keeps_the_refusal`
and the released-root condition row moved, so all seven were migrated into
this card's lock under K1's exact declarations (`migrated_k1_*`), with their
new answers:

| K1 row | pinned (base) | now |
|---|---|---|
| released after the address | Unknown (`unknown_alias:t`, gate) | Safe |
| owned local | Unknown (gate) | Safe |
| released before the address | Unknown (`unknown_alias:t`, gate) | Unknown (`unknown_alias:t`) |
| owned local released first | Unknown (gate) | Unsafe (`unknown_alias:t`, `UseAfterRelease`) |
| whole address elsewhere (`g(&(t))`, `g` uncontracted) | Unknown (uncontracted `g`, gate) | Unknown (uncontracted `g`) |
| incremented (`(t)++`) | Unknown (gate, increment) | Unknown (increment) |
| released root in a condition | Unknown (`unknown_alias:t`, branch condition) | Unknown (`unknown_alias:t`) |

Each move is this rule's reading: the gate's text leaves because the address
is now read, and the other event keeps its own refusal or obligation. The two
Safe rows and the Unsafe row are those of §4's table under K1's richer
struct.

No corpus measurement was run on this card (no `--full`/`--landing`, per the
common brief); the integrator's merged-tip gate carries the pinned corpus. The
K1 report recorded this shape as a probe row with no counted corpus rows.

## 5. What stays open

Nothing of the follow-up's DISCHARGE: the alias reading for W44's member
address, its per-base obligations, Lean parity, fixtures (released, reassigned,
union and incomplete aliases) and a measurement are all delivered. A struct
the shared record reader refuses (a nested member definition) stays
unreadable for the address, as for the keyword spelling; that is FQ-12's
`CG10-W44-NESTED-RECORD-KEYWORD-BASE` territory and not registered again.

## 6. Findings

* Rules 61a (FQ-12) and 61b each read the function's alias-spelled bases with
  the same declaration test (`A * B`, unique, `Opaque`), FQ-12's in
  `typedef_alias_actual::AliasBases` (with its partial-record extension) and
  this card's in `typedef_alias_member_address::AliasRecordBases` (rule 61's
  complete table only). At integration the two readers can share one table:
  a base FQ-12 admits through rule 61's table is exactly a base this card
  admits. Not merged here (the brief forbids merging FQ-12).

## 7. Files likely to conflict

`crates/qcore-c-gateway/src/legacy_c.rs` (FQ-12 adds `alias_bases` beside
`collection_types`; this card adds `alias_record_bases` after
`sizeof_operands`, in the parser literal, the struct and the helper functions),
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs` (FQ-12 changes
`recognise`'s and `pointer_read`'s signatures and `candidate_arguments`; this
card keeps `recognise`'s signature and adds a match after it in
`candidate_arguments` and an `or_else` in `reclassified_with_borrowed_actuals`),
`crates/qcore-c-gateway/src/legacy_probe_state.rs`,
`tests/unit/legacy_probe_state.rs`, `src/lib.rs`,
`tests/fixtures/adversarial_never_safe.json`,
`tests/support/rule_entry_points.rs` (both append at the end), and the
generated `proof/QCore.lean`, `docs/agents/gateway.md`, `docs/agents/README.md`,
`docs/reports/INDEX.md`.

## 8. Gate

The scoped gate ran on tip `aa6d1871e` (base `1e576b48c`; never `--full` or
`--landing`). Logs are under the untracked `private/gate-2/` and `private/fq21/`.

| command | exit | counts |
|---|---|---|
| `env.sh python3 scripts/gate_scope.py --base 1e576b48c --out private/gate-2`: submodules | 0 | 1 submodule |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| clippy (`cargo clippy --all-targets -- -D warnings`) | 0 | |
| lean (`check_lean_audits.py`, whole run: a proof root changed) | 0 | 658 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 929 tests |
| rust suite (`run_test_binaries.py`) | 0 | 765 units, 11,144 passed, 0 failed, 25 ignored |
| probes `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |
| gate overall | 0 | |
| Windows Clippy: `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` (on `77e27978a`) | 0 | `private/fq21/clippy-win.log` |
| `gateway_verdicts.py check --base 1e576b48c` | 0 | 14 locks, 313 gateway tests |
| `gen_decision_vectors.py --check` | 0 | 25 vector files |
| LLP64 fixture scan over the changed tests | 0 | 0 counted |
| `apply_amendments.py … --check`, `check_report_hygiene.py` | 0, 0 | |

The first scoped gate, on `77e27978a` (`private/gate/`), exited 1: the rust
suite failed exactly two tests (11,143 passed), both in
`k1_call_actual_access.rs`, the pins §4.1 migrated. Every other step passed
there too (Lean 658 audits, Python 929 tests).

## Integration fix (FQ6)

FQ-21 branched before FQ-12 (rule 61a) and its FL-05 cast-boundary fix
(`901401725`) landed. At the FQ6 merge:

* **Composition with rule 61a.** `recognise` is asked first with FQ-12's
  table (`alias_bases`, position-gated); rule 61b's `alias_member_read` is
  asked only when that refused and only where the position admits a read, in
  `candidate_arguments` and as the `or_else` in rule 12k's
  `reclassified_with_borrowed_actuals`. The shapes are disjoint (61a reads the
  pointer-member read `B->F`, 61b the non-pointer member address `&B->F`), and
  their base tests agree (exact `A * B`, unique, `Opaque`, rule 61's table);
  61a's partial-record extension (2) is not used by 61b, so 61b admits no base
  61a refuses on a fail-closed ground. Every W44 premise after recognition
  still decides.
* **FL-05 cast boundary.** Hook H-U (rule 12h (3)) now withholds
  `alias_record_bases` as well as `alias_bases` while lowering an uncast
  statement (`legacy_cast_semantics.rs`, `uncast_value_statement`), by FQ-12's
  argument: a cast the typed actual reader refuses (a `union` pointee, a
  `punned-view`) must not be removed into an `&B->F` read through the alias.
  Measured before the fix: no case reopened (every cast over `&t->n` through
  `t_t *t` or `struct t *t` with a binding event kept the gate's refusal), so
  the fix is defensive and flips no verdict. Ten locked controls
  (`cast_alias_*`, `cast_keyword_*`: union pointee, punned view, their owned
  local forms, and a byte view, both spellings) join the suite's lock (30 to
  40 cases, the 30 earlier cases unchanged), and
  `a_cast_the_typed_actual_refuses_is_never_read_through_the_alias` asserts
  the union and punned forms are never `Safe`. Lean:
  `an_uncast_statement_reads_no_alias` and
  `a_spelled_statement_reads_the_positions_alias` in
  `QCore.TypedefAliasMemberAddress`, audited.
* FL-05's controls (`fl_05_typed_actual_cast_sizeof.rs`) and FQ-12's cast
  controls (`typedef_alias_actual.rs`) stay as pinned with FQ-21 merged.
