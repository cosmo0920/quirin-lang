# FQ-17: K3-SELF-OR-LITERAL-ERRMSG-STORE

Card FQ-17 of the rolling follow-up queue (Batch E, triaged by
[FT-4](../ft-4-followup-triage/README.md), row 51: effort S, area gateway, no
dependency). Base `b5b08dea4`. Gateway rule [10v](../../agents/gateway.md#constraint-10v),
amended; no new rule id. Source of the follow-up:
[K3-POINTER-VALUED-STORES](../archive/wave-48/k3-pointer-valued-stores/README.md) section 3.

**Increment.** nanopb's error macros are now read where they move no custody.
`PB_SET_ERROR(stream, msg)` (`stream->errmsg = (stream)->errmsg ?
(stream)->errmsg : (msg)`) is rule 10v's new neutral value class
`self-or-neutral`: the stored value is the place's own value or a string
literal or null, chosen by a test of the place. `PB_RETURN_ERROR` (`return
PB_SET_ERROR(stream, msg), false;`) is read as the store, then `return 0;`.
A parenthesised store statement `(P = V);` is read as `P = V;`. In a BASE/TIP
reproduction over librdkafka's `pb_decode.c` and `pb_encode.c`, exactly one row
moves, `decode_pointer_field` from Unknown to Safe. That is the one row the K3
census freed alone. 21 return-position leaves are gone. Every other return keeps
its refusal, because an earlier refusal in the same body leaves the owner
unresolved. `QCore.PointerStoreSelfOrNeutral` adds 19 audited theorems.

**Check before building.** `git log b5b08dea4 --grep K3-SELF-OR-LITERAL-ERRMSG-STORE`
is empty. The follow-up is still in `named_followups`, with the text the
triage quotes. No route read the shape at the base. A probe at the base
reproduced the refusals: `stream->errmsg = stream->errmsg ? stream->errmsg :
"x";` was refused with `indirect memory access is outside the resource
projection`, and the `PB_RETURN_ERROR` return with `unmodeled call, aggregate
or indirect access in return expression`.

## 1. What changed, file by file

**Behaviour change.** The diff touches `crates/*/src`. Three admissions are new;
everything else in it is a behaviour-preserving extraction.

- `crates/qcore-c-gateway/src/pointer_store_self_or_neutral.rs` (new):
  `read` admits `P = P ? P : N` or `P = P ? N : P` under parentheses and
  `NoOp`/`BitCast` conversions. The condition must be a read of `P`, either
  bare (C11 6.5.15p4; Clang spells no conversion) or under `PointerToBoolean`.
  Exactly one arm must read `P`, and the other arm must be `classify_value`'s
  `Null` or `StringLiteral`. Every `P` is compared with
  `same_place_through_parentheses`. The value then yields the two reads that
  carry their own per-hop obligations.
- `crates/qcore-c-gateway/src/pointer_store.rs`: new variant
  `ValueClass::SelfOrNeutral` (code `self-or-neutral`, neutral), with its
  `Deserialize` entry. `classify_store` now returns a `Refinement` (`Derived`
  or `SelfOrNeutral`) and asks the new reading after K3's, only for a value
  classified `Other`. `read_store` puts the two reads on the reader's plan.
  New `parenthesised_store` helper.
- `crates/qcore-c-gateway/src/pointer_store_derived.rs`: `same_spelling` is
  now `compare(.., false)`, which behaves as before. `compare(.., true)` is
  exported as `same_place_through_parentheses`, and `loaded_place` is now
  `pub(crate)`.
- `crates/qcore-c-gateway/src/legacy_pointer_store.rs`: one `value_class` arm.
- `crates/qcore-c-gateway/src/typed_access_path.rs`:
  - `Reader::statement` has one new arm. A parenthesised `=` into a pointer
    place goes to rule 10v's `read_store`; before, `expression` refused every
    parenthesised `=`.
  - New `StatementIndex::statement_of_node`: the statement reader over a given
    node. A return's operand is not a statement candidate of the index.
- `crates/qcore-c-gateway/src/legacy_store_comma_return.rs` (new, an
  `impl Parser` module declared in `legacy_c.rs`):
  - `store_and_constant` reads `(STORE), K`. The match goes through
    parentheses and through the integral conversion C applies to the whole
    return value (`IntegralToBoolean` in nanopb's `bool` functions). It needs
    exactly two operands, a plain `=` into a pointer place, and an integer
    literal `K` (possibly negated).
  - `store_comma_return` checks for a scalar result. It lowers the store as
    the statement lowering does (accepting only W45's `SubObjectStore` or rule
    10v's `PointerStore`). If that fails, it reads rule 10v's store from the
    store's own node, with the return's refusal as its fallback. It then
    pushes a `NoOp` return.
- `crates/qcore-c-gateway/src/legacy_elaboration.rs`: in `elaborate_return`,
  where the elaborator's graph refused (a pointer store is CG11's), the hook
  asks `store_comma_return` and otherwise returns the same refusal.
- `crates/qcore-c-gateway/src/legacy_c.rs`: the module declaration.
  `typed_path_statement`'s plan lowering is extracted unchanged into
  `typed_plan_instruction`.
- `crates/qcore-c-gateway/src/lib.rs`: `mod pointer_store_self_or_neutral;`.
- `proof/QCore/PointerStore.lean`: a `selfOrNeutral` constructor, added to
  `Value.neutral`. Its 18 theorems are unchanged and hold. `NeutralInitSummary`
  rebuilt unchanged: rule 116 does not count the new class as a neutral
  constant.
- `proof/QCore/PointerStoreSelfOrNeutral.lean` and
  `proof/AuditPointerStoreSelfOrNeutral.lean` (new). Generated:
  `proof/QCore.lean`.
- `docs/agents/rules/10v.md`. Generated: `docs/agents/gateway.md` and
  `docs/agents/README.md`.
- Tests:
  - `tests/k3_self_or_literal_errmsg_store.rs` (new, 8 tests) and its
    verdict lock `tests/locks/k3_self_or_literal_errmsg_store.verdicts.lock`
    (26 cases, 13 Safe / 13 Unknown, synced with `--rule 10v`),
    `tests/unit/pointer_store_self_or_neutral.rs` (new, 3 tests) and
    `tests/unit/legacy_store_comma_return.rs` (new, 3 tests).
  - The new class code was added to the exhaustive class lists in
    `tests/unit/pointer_store.rs`, `tests/unit/audit_ir_fragments.rs` and
    `tests/unit/neutral_init_summary.rs` (refused by rule 116).
  - `DECISION_VECTORS` (19 rows) is unchanged. The new class's decision is
    bound by this module's own `DECISION_ROWS` and `decisionRows`.
  - **One pinned verdict moves, by design.**
    `tests/cg08_casts_and_type_queries.rs`'s
    `the_nanopb_comma_return_still_refuses_past_the_boolean_conversion`
    pinned exactly this card's shape (`bool` `PB_RETURN_ERROR` into an
    untracked formal) as `Unknown`. It is now
    `the_nanopb_comma_return_is_read_past_the_boolean_conversion`,
    asserting `Safe`; the only reason for the move is this card's reading.
    The first scoped gate run caught it (section 6). Because the suite is in
    `LEGACY_UNLOCKED_GATEWAY_TESTS`, the flip migrates it (user decision 3):
    its `gs` reports every route-G case to a replay, a new
    `verdict_lock_matches` pins all 49 cases in
    `tests/locks/cg08_casts_and_type_queries.verdicts.lock` (27 Safe /
    13 Unsafe / 9 Unknown, synced with `--rule 10v`; the route-T test is not
    replayed), and the suite is removed from the allowlist in
    `scripts/gateway_verdicts.py`. The other 48 cases keep the verdicts their
    inline assertions state.

**Why it is sound.** The stored value is either the place's current value
(storing it back changes no reference relation) or a value with static
storage or null (rule 10v's neutral classes). So the owner gains no reference
it did not hold, other than a static one. The class is neutral, so the owner
decides exactly as for every neutral value: untracked admits, while tracked or
unresolved keeps the gate's refusal. Rule 10v's old-value check stands, and
the reads carry the place's per-hop obligations. A body with the store
publishes no summary (`has_pointer_store`). Rule 116 does not admit the class
as a neutral constant. Rule 70 counts the store as an overwritten path, as it
does every neutral store.

For the return, C11 6.5.17p2 says the comma's left operand is a void
expression and a sequence point follows. The right operand is a literal that
evaluates nothing. So the return is exactly the statement followed by `return
K;`. With a scalar result, `K` carries no custody, and the exit escapes
nothing.

A store the statement lowering admits is admitted alike in the comma. For
example, rule 70's retention `return (s->buf = b), 0;` is `Safe`, as `s->buf =
b; return 0;` is (control in `the_comma_store_is_decided_as_its_statement`). A
store whose flow premise fails becomes the return's own refusal, byte for byte
(`RETURN_REFUSAL`, `writes = expression_writes(expression)`). Such a return
stays `Unknown` with its old reason. The access node goes through no
derived-return view (its frame is set, as for every rule-10v store), so rule
119's summaries are not read differently.

**Refused, by name** (controls in section 3):
- for the value: a condition other than the place; an arm with another
  object's value; a formal's pointer or a read of another place as the other
  arm; both arms the place; nanopb's nested `substream.errmsg ? … : "…"` arm;
- for the return: a non-constant value, a pointer result, two stores, a
  compound assignment, a call, and a store the statement lowering refuses
  (another object's pointer read).

## 2. Theorems (`QCore.PointerStoreSelfOrNeutral`, 19, audited)

- **The reading:** `not_a_conditional_refuses`, `another_condition_refuses`,
  `no_own_arm_refuses` and `a_non_neutral_other_arm_refuses`.
  `admitted_only_when`: an admitted reading tests the place, reads it in
  exactly one arm, and has a neutral other arm.
- **The decision:** `a_refused_reading_keeps_the_refusal` (`valueShape`,
  whatever the owner). `an_admitted_reading_is_decided_by_the_owner` (admit
  iff untracked). `decision_rows_hold`.
- **The vectors:** `reading_vectors_hold` covers 12 vectors.
- **References:**
  - `offset_zero`.
  - `a_self_store_adds_no_reference`, via K3's
    `a_derived_store_adds_no_reference` with offset 0.
  - `a_neutral_store_adds_only_static`.
  - `a_self_or_neutral_store_adds_no_reference`: either branch adds no
    reference beside a static one.
- **The return comma:**
  - `the_return_comma_is_read_exactly_when`: all five facts hold.
  - `a_refused_store_keeps_the_return_refused`,
    `a_non_constant_value_keeps_the_return_refused` and
    `a_pointer_result_keeps_the_return_refused`.
  - `the_lowering_is_the_comma`: the store-then-return lowering equals C's
    comma over any state.
  - `the_returned_value_is_the_constant`.

Each depends on `propext` and `Quot.sound` only, or on no axiom. No `sorry`,
no project axiom.

**Rust binding:**
- `every_reading_vector_is_clangs_reading` runs Clang over the 12
  `READING_VECTORS` and checks `read` and `classify_store`.
- `self_or_neutral_lean_vectors_match_the_rust_tables` checks
  `readingVectors` and `decisionRows`, row by row.
- `every_comma_vector_is_clangs_reading` runs Clang over the 9 `COMMA_VECTORS`,
  and `comma_lean_vectors_match_the_rust_table` checks them against the Lean
  table.
- `the_integral_conversion_of_the_whole_return_is_read` covers the `_Bool`
  return.

**Stated, not proved** (trust boundary 28):
- faithful Clang extraction of types, cast kinds, declaration ids and
  spellings;
- the Lean–Rust correspondence;
- P-CG11-CALLER-SLOT, unchanged;
- C11 6.5.17p2 and 6.5.15p4, as the model's `comma` and the reading's
  condition.

## 3. Controls (`tests/k3_self_or_literal_errmsg_store.rs`)

| Test | Kind | Bodies |
|---|---|---|
| `the_self_or_literal_store_is_admitted` | positive | `PB_SET_ERROR` expanded (parenthesised statement), the unparenthesised store, the own value in the else arm, a `void *` place with `0` |
| `the_return_comma_is_the_store_then_the_constant` | positive | `PB_RETURN_ERROR` in `int` and `_Bool` functions, guarded as nanopb's readers use it, `(P = "x"), -1` |
| `the_comma_store_is_decided_as_its_statement` | parity | statement and comma forms decide alike (rule 70's retention, a string store) |
| `a_value_that_may_add_a_reference_keeps_the_refusal` | negative | formal's pointer in the other arm, another object's value, a non-place condition, both arms own: `Unknown`, IND refusal |
| `another_return_comma_keeps_the_refusal` | negative | pointer result, non-constant value, refused store, two stores: `Unknown`, RET refusal |
| `a_tracked_or_released_owner_is_never_safe` | adversarial | tracked owner, released owner (statement and return), release through the kept value |
| `a_body_with_the_store_publishes_no_summary` | summary gate | callee `Safe`, its caller not |
| `verdict_lock_matches` | lock | every case above, verdict and diagnostics pinned |

## 4. Measured movement (unit reproduction)

The reproduction was measured once. Its harness is shipped as
[scripts/unit_probe.rs.txt](scripts/unit_probe.rs.txt), a throwaway test that
was never a cargo target here, with [scripts/run.sh.txt](scripts/run.sh.txt)
and [scripts/compare.py](scripts/compare.py).

Setup:
- **Inputs.** librdkafka's nanopb (`lib/librdkafka-2.15.0/src/nanopb`) in a
  local Fluent Bit checkout at `1e4c96b8c`, preprocessed by Clang 21 with `-E
  -P -I<librdkafka>/src` (default options, so `PB_NO_ERRMSG` is unset).
- **Analysis.** `analyze_legacy_c_translation_unit` with
  `cycle19-resource-contracts.json`.
- **BASE.** `git archive b5b08dea4`, built in a private target directory.
- **TIP.** The implementation tree.

Raw logs are kept private. Their SHA-256 digests:
- `pb_decode.i`: `b16424e0…f397e`
- `pb_encode.i`: `07cecfee…0ffde`
- BASE/TIP decode logs: `8f95dedf…a60e1` / `b78f0e1a…4db`
- BASE/TIP encode logs: `ad360ed8…aeeef` / `16637fba…28bf`

The per-function result is [evidence/unit-reproduction.json](evidence/unit-reproduction.json).

| Unit | Rows BASE | Rows TIP | RET leaves | IND leaves | Moved |
|---|---|---|---:|---:|---|
| `pb_decode.c` | 2 Safe / 35 Unknown | 3 Safe / 34 Unknown | 50 → 35 | 23 → 23 | `decode_pointer_field` Unknown → Safe |
| `pb_encode.c` | 1 Safe / 29 Unknown | 1 Safe / 29 Unknown | 18 → 12 | 17 → 17 | none |

No new diagnostic appears anywhere. No Safe row moves, and nothing becomes
Unsafe.

The TIP parity stream (`pointer-store-flow` rows) explains the 47 remaining
`PB_RETURN_ERROR` leaves. The flow decided `self-or-neutral` stores 108 times
`admit` (untracked owner) and 294 times `unresolved-owner`. Each remaining
leaf sits after an earlier refusal in its body (an indirect callback in a
branch condition, an uncontracted call). That refusal leaves `stream`'s chain
unresolved, so the store keeps the return's refusal by design. These rows are
`Unknown` for their other leaves. That is the census's "1 row freed alone".

Two `errmsg` stores stay refused by classification:
- `pb_close_string_substream`'s `stream->errmsg = substream->errmsg`
  (`pointer-read`);
- `decode_callback_field`'s nested `substream.errmsg ? … : "callback failed"`
  arm (`other`).

| Prediction (K3 census, 11-24) | Outcome |
|---|---|
| `decode_pointer_field` is freed alone | **Held**: Unknown → Safe |
| the other `PB_RETURN_ERROR` rows keep other leaves | **Held**: no other row moves |
| no Safe → non-Safe, no Unknown → Unsafe | **Held** |
| callers do not move (no summary) | **Held** on the fixture (`a_body_with_the_store_publishes_no_summary`); the units' callers did not move |

The pinned corpus and the `current` report were not run, because the
integrator's landing gate is the arbiter. No corpus figure is claimed.

## 5. Open, findings, conflicts

- **Open.** Nothing of this follow-up stays open, and no follow-up is
  registered. The 294 unresolved-owner decisions above come from the earlier
  refusals in those bodies (each with its own tracked owner: indirect
  callbacks, uncontracted calls), not from this shape. They clear when those
  refusals do.
- **Finding.** A parenthesised expression statement holding any rule-10v
  store was refused at the base (`expression` refuses every parenthesised
  `=`). It is now read as the store. This is part of the change and is
  measured above: no IND leaf moved in the two units.
- **Files likely to conflict:**
  - `crates/qcore-c-gateway/src/pointer_store.rs` (value class list,
    `classify_store`, `read_store`);
  - `typed_access_path.rs` (one arm, one method);
  - `legacy_elaboration.rs` (`elaborate_return`);
  - `legacy_c.rs` (module list, `typed_path_statement` split);
  - `lib.rs`;
  - `proof/QCore/PointerStore.lean`;
  - `docs/agents/rules/10v.md`;
  - generated `proof/QCore.lean` and `docs/agents/{gateway,README}.md`.

## 6. Gate

Every command ran through `sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh`; logs are in the worktree's `private/`.

| Command | Exit | Counts / note |
|---|---:|---|
| `gate_scope.py --base b5b08dea4 --out private/gate` (run 1, head `2efde7d9c`) | killed | submodules 0, fmt 0, clippy 0, Lean 0 (657 audits), Python 1 (922 tests, 3 failures: the new suite had no verdict lock); stopped (my own PIDs) while its Rust suite waited in the queue |
| `gate_scope.py --base b5b08dea4 --out private/gate` (run 2, head `e37ce157e`) | 1 | submodules 0, fmt 0, clippy 0, Lean 0 (**657** audits), Python 0 (**922** tests), Rust suite 101 (763 units, 11,130 passed, **1 failed**, 25 ignored: cg08's pinned nanopb refusal, re-pinned above), both re-evaluation probes 0 |
| `gateway_verdicts.py check --base b5b08dea4` (after the cg08 migration) | 0 | 13 locks, 311 top-level gateway tests |
| `python3 -m unittest scripts.tests.test_gateway_verdicts` | 0 | |
| `cargo test -p qcore-c-gateway --test cg08_casts_and_type_queries` (via sync) | 0 | 16 passed |
| `cargo test -p qcore-c-gateway --test k3_self_or_literal_errmsg_store` | 0 | 9 passed |
| `cargo test -p qcore-c-gateway --lib` and `--test k3_pointer_valued_stores --test cg11_pointer_stores` | 0 | 1,781 / 5 / 12 passed |
| `gate_lean.py --module QCore.PointerStoreSelfOrNeutral … --audit AuditPointerStoreSelfOrNeutral.lean …` | 0 | 5 targets, 3 audits |
| `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | |
| LLP64 fixture scan over the changed tests | 0 | 0 counted |
| `apply_amendments.py … --check`, `check_report_hygiene.py` | 0, 0 | |

Run 2's one failure is the attributed re-pin above. The fix commit only
touches that suite's test, its lock and the allowlist. A third full run is
left to the integrator's landing gate (the Rust suite queued about 2.7 hours
here). The re-pinned suite, `gateway_verdicts` check and its Python tests
were rerun and pass.
