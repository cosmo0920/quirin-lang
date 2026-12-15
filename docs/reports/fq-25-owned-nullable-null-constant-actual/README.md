# FQ-25: OWNED-NULLABLE-NULL-CONSTANT-ACTUAL

Card **FQ-25**, follow-up `OWNED-NULLABLE-NULL-CONSTANT-ACTUAL` (found by
ONIGMO-PROVIDER-PLUGIN; triage FT-4, effort S, gateway). Base `7990ad584`,
branch `card/fq-25-owned-nullable-null-constant-actual`. Commits: lock
migration `2f2c802e2`, implementation `b942907d0`, records (this report).

## Increment paragraph

See `increment_paragraph` in
[integration-amendments.json](integration-amendments.json).

## The finding and the fix

Contract specification §C04.2 says `resource_owned(p, n)` needs live
tracked custody at `p` "unless modeled NULL under `nullable`". The flow's
`Owned` check (`require_live_resource`) only reads a place actual. A null
constant has no place, so `onig_search(reg, s, e, s, e, 0, 0)` was refused
with `arguments do not match resource contract` (`report_unsupported_contract`).

Rule 122 reads a position as **no object** only when all four hold:

1. It is declared `resource_owned(p, nullable)`.
2. No kind or other clause names it. That excludes the reallocated,
   removed or derived result's parameter, an owner of a stored or removed
   position, and any container, counted-user, link, link-precondition,
   confined-write, interior or failure-use clause.
3. The callee is a declaration of the plain function map under its own
   name. A minted callee (`legacy_reserved_spelling::is_reserved`) keeps its
   positions. Examples are a retaining declaration's custody contract, a
   relational disposition class, a hold or a withdrawal. Their extra clauses
   live outside `ResourceFunctionContract`, so they could name the position
   without this card seeing it.
4. The actual is one of §C04.5.1's structural spellings of the pointer
   literal `0`: exactly what a pointer premise of `0` admits.

The classifier rewrites such a position to `resource_borrowed` with no
place. This is the mechanism card CURRENT-CONTEXT-NEW-TRIAGE already uses for
static-held positions. Every other position keeps its check. The reading is a
strict widening and only replaces that refusal.

## What changed, file by file

- `crates/qcore-c-gateway/src/owned_null_constant.rs` (new): the pure
  decision. `read_position` (the Lean `readPosition`), `position_mode`,
  `named_elsewhere` (condition 2), `null_positions` and `borrowed_at`.
  - The unit tests bind the decision vectors and the admitted and refused
    spellings.
  - Each named-clause class is tested: kind, realloc input, owner,
    counted-user, confined write and container parameter.
  - The other modes and a missing actual are tested too.
- `crates/qcore-c-gateway/src/legacy_literal_premise.rs`:
  `null_pointer_constant_spelling`, which is `satisfies_premise` at a pointer
  premise of `0`. It is the one structural recogniser of §C04.5.1, and the
  existing spelling tests pin it.
- `crates/qcore-c-gateway/src/legacy_classify.rs`: one hook after the
  static-held rewrite. If the callee is not minted, it computes the
  no-object positions, clears their places and rewrites them to borrowed.
- `crates/qcore-c-gateway/src/legacy_reserved_spelling.rs`: `is_reserved`
  is now `pub(crate)`. This is a visibility change only.
- `crates/qcore-c-gateway/src/lib.rs`: the module declaration.
- `crates/qcore-c-gateway/tests/owned_nullable_null_constant.rs` (new
  suite, with lock `locks/owned_nullable_null_constant.verdicts.lock`).
  - Synthetic `n_*` declarations.
  - Six positive rows: `0`, `((void *) 0)`, `(void *)0` and `(0L)` at the
    nullable position, a live object there, and a null-tested slot at the
    nonnull position.
  - Ten refused rows: a null constant at the nonnull position (two
    spellings), an unguarded or freed object, `(char *) 0`, `0x0`,
    `(void *) 1`, a realloc input `n_grow(0, 16)` and a retaining
    declaration's `n_keep(0, "k")` (minted callee). `keep_live` is Safe,
    which shows the retaining declaration itself is admitted.
- `crates/qcore-c-gateway/tests/onigmo_user_crate_fixtures.rs`
  - First commit: a `verdict_lock_matches` test over the 27 fixture rows,
    with the lock synced at the base behaviour. The suite also left
    `LEGACY_UNLOCKED_GATEWAY_TESTS` in `scripts/gateway_verdicts.py`.
  - Second commit: four rows moved from refused to admitted, and the
    refusal-reason pins were updated.
- `crates/qcore-c-gateway/tests/vectors/owned_null_constant.vectors.json`
  (new, 7 rows) and its generated
  `proof/QCore/Vectors/OwnedNullableNullConstantVectors.lean`.
- `proof/QCore/OwnedNullableNullConstant.lean`,
  `proof/AuditOwnedNullableNullConstant.lean` (new); `proof/QCore.lean`
  (generated).
- `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`
  (two must-never-be-Safe cases citing rule 122: `q_mutate(0)` and
  `q_mutate(((void *) 0))` at a nonnull owned position) and
  `tests/support/rule_entry_points.rs` (rule 122's entry point), the
  enrollment `test_adversarial_enrollment` requires of a new rule.
- `docs/agents/rules/122.md` (new); `docs/agents/gateway.md` and
  `docs/agents/README.md` (generated).

No other change under `crates/*/src` or `compiler/src`.

## Theorems (`QCore.OwnedNullableNullConstant`, all audited, `propext` at most)

| Theorem | Statement |
|---|---|
| `no_object_only_at_a_plain_nullable_owned_null_constant` | `readPosition i = .noObject` only for mode `ownedNullable`, not named, actual `nullConstant` |
| `every_old_admission_stands` | the new check admits whatever the old one did |
| `a_new_admission_is_a_no_object_reading` | a new admission (old refused) is a no-object reading |
| `a_nonnull_position_is_unchanged` | at `ownedNonnull` the check is the old one |
| `a_named_position_is_unchanged` | at a named position the check is the old one |
| `another_actual_is_unchanged` | for any other actual the check is the old one |
| `a_no_object_reading_meets_the_requirement` | under the premise that a null constant denotes NULL, the no-object reading meets `resource_owned(p, nullable)`'s precondition |
| `null_never_meets_a_nonnull_requirement` | NULL never meets `resource_owned(p, nonnull)` (why nonnull is excluded) |
| `a_no_object_reading_changes_no_obligation` | the admitted position's effect is the identity on the resource state |
| `position_vectors_hold` (generated) | the 7 shared vector rows |

Premises stated, not proved (trust boundary 28):
- the §C04.5.1 spellings denote the null pointer (C11 6.3.2.3p3);
- Clang token extraction is faithful;
- the Lean model corresponds to the Rust, which is maintained by review and
  the shared vectors.

## Verdict movement

The `onigmo_user_crate_fixtures` lock first pins the base behaviour
(`2f2c802e2`). The implementation then moves these rows, with
`rule_citation: "122"`:

| Row | Base | Now | Attribution |
|---|---|---|---|
| `search_no_region` | Unknown (`UnknownAlias reg`, `arguments do not match … onig_search`) | Safe | `((void *) 0)` at `resource_owned(region, nullable)` |
| `match_no_region` | Unknown (`UnknownAlias reg`, `arguments do not match … onig_match`) | Safe | `0` at `resource_owned(region, nullable)` |
| `search_after_compile` | Unknown (`arguments do not match … onig_search` only) | Safe | the region's `0`; the `reg != 0` test already refined the out slot |
| `search_after_null_exit` | Unknown (`arguments do not match … onig_search` only) | Safe | the region's `0`; the `if (!reg) return` exit already refined it |
| `compile_use_after_free` | Unknown (`UnknownAlias reg`, `arguments do not match …`) | Unknown (`UnknownAlias reg`) | the region leaf is gone; the use after free still refuses |
| `search_failed_compile` | Unknown (`UnknownAlias reg`, `arguments do not match …`) | Unknown (`UnknownAlias reg`, `resource call with a formal embedded in an unmodeled expression`) | the region leaf is gone. The `(int)` cast statement is now refused by the formal-expression gate, which the old refusal had masked. Still Unknown. |

In `search_no_region` and `match_no_region`, the base `UnknownAlias reg`
leaf went with the region's refusal. `reg` is a formal, and the same call
with a live region (`search_region`) was already Safe. Every other locked
row (`gateway_verdicts.py check --base 7990ad584`: 18 locks) is unchanged.

Fluent Bit corpus: no movement is expected, and none was measured.
- The Onigmo crate is not in `providers/contract-load-path.json`.
- Every in-load-path `resource_owned(p, nullable)` position is a reallocated
  result's input (`flb_realloc`, `flb_realloc_z`, `cfl_sds_increase`,
  `cfl_sds_cat`, `rd_realloc`, `mk_mem_realloc`), which condition 2 excludes.
- The `resource_on_return(…, resource_owned(…, nullable))` dispositions are
  minted relational classes, which condition 3 excludes.

## What stays open

Nothing of this follow-up remains. The reading is deliberately narrower than
C:
- Null pointer constants that §C04.5.1 refuses (`0x0`, `'\0'`, `(char *) 0`)
  are not admitted.
- Nor is a null constant at a kinded pointer position (`stream`,
  `directory`, `dynamic_library`) or at a minted callee's position.

No current fixture or corpus row needs either, so neither is registered.

## Findings

- **RETAINING-OUT-SLOT-NULL-REFINEMENT was misattributed.** The
  base-behaviour lock shows that `search_after_compile` and
  `search_after_null_exit` were refused only by their region's null
  constant. Neither carried a leaf on `reg`. The null test already refines
  the identity `onig_new`'s out slot binds. The follow-up is retired with
  this card's evidence, and the unguarded control (`unguarded_slot`) still
  refuses.
- `search_failed_compile` now reports the formal-expression refusal that
  the region leaf had masked. The row stays Unknown.

## Files likely to conflict

- `scripts/gateway_verdicts.py`: one allowlist line removed.
- `crates/qcore-c-gateway/src/lib.rs`: one module line.
- `crates/qcore-c-gateway/src/legacy_classify.rs`: one hook beside the
  removed-result null block.
- Generated files: `proof/QCore.lean`, `docs/agents/gateway.md`,
  `docs/agents/README.md` and `docs/reports/INDEX.md`.
- Rule id `122`: renumber it if another card claims it first.

## Gate

Scoped card gate `gate_scope.py --base 7990ad584` at tip `77d33d4d5`: exit 0,
8 steps passed ([gate.json](gate.json); log `private/fq25/gate2.log`).
Submodules 0, fmt 0, clippy 0, Lean 0 (661 audits), Python 0 (933 tests),
rust suite 0 (771 units, 11189 passed, 0 failed, 25 ignored), both
reevaluation probes 0. An earlier run at `964ddc4ed` failed only the Python
enrollment tests (rule 122 was not yet enrolled; fixed in `77d33d4d5`) and
was stopped before its rust suite.


| Command | Exit | Counts / log |
|---|---|---|
| `gateway_verdicts.py sync --suite onigmo_user_crate_fixtures` (base behaviour) | 0 | 27 cases; `private/fq25/sync-base.log` |
| `gateway_verdicts.py sync --suite owned_nullable_null_constant --rule 122` | 0 | 16 cases; `private/fq25/sync-new2.log` |
| `gateway_verdicts.py sync --suite onigmo_user_crate_fixtures --rule 122` | 0 | 27 cases, 4 → Safe; `private/fq25/sync-onig2.log` |
| `gateway_verdicts.py check --base 7990ad584` | 0 | 18 locks, 316 gateway tests |
| `gate_lean.py` (module, vectors, audit) | 0 | 2 targets, 1 audit; `private/fq25/lean2.log` |
| `cargo test -p qcore-c-gateway --lib` | 0 | 1800 passed, 2 ignored; `private/fq25/lib.log` |
| `cargo clippy -p qcore-c-gateway --all-targets -D warnings` (Linux, `x86_64-pc-windows-msvc`) | 0, 0 | `private/fq25/clippy.log`, `clippy-win.log` |
| `cargo fmt --all -- --check` | 0 | |
| `cargo test -p qcore-c-gateway --test adversarial_never_safe` | 0 | 6 passed; `private/fq25/adv.log` |
| LLP64 fixture scan (both test files) | 0 | 0 counted |
| `apply_amendments.py … --check` | 0 | |
