# FQ-70: GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS

Card FQ-70, base `ab2109b6f`, branch
`card/fq-70-gapo-uncast-actuals-after-later-lowering`, implementation
`1e6bb638c` (lock `31fb550e2`, format `902898d05`). The follow-up came from
[GAPO-RETURN-CORRECTNESS](../archive/language-and-tooling/gapo-return-correctness/README.md).
Triage: [FT-3](../ft-3-followup-triage/README.md).

## Increment

The increment paragraph is in
[integration-amendments.json](integration-amendments.json)
(`increment_paragraph`).

## 1. Check before building: what was still open

The follow-up says that hook H-U0 (rule 12h) is asked only of a statement's
first classification. A route that re-classifies the statement later (W44,
10u, 10y, 11w, an elaborated piece) would then read a cast actual such as
`(void *) t` as no place.

Probed at base, that premise is **partly stale**. Since rule 12y, the lexical
classifier reads a one-cast view of a plain name at a `Borrowed` position as
the name, in every classification (`contract_argument_place` →
`cast_place`). So `q_free((void *) t); cg_pair((void *) t, r->code + 1);`
(re-classified by W44) gives `cg_pair [Some("t"), …]`, which is `Unknown`
(`UnknownAlias t`) at base. A member-chain view is read by W44's FL-05 typed
reader, and a variadic-tail view by rule 12g's tail reader.

The gap is still real for spellings no reader reads. Measured at base
`ab2109b6f` with the controls of this card:

| Statement after `q_free((void *) t)` | Lowered by | Base | Tip |
|---|---|---|---|
| `cg_pair((char *)(void *) t, 1);` | first classification (H-U0 read one cast) | **Safe** | Unknown |
| `cg_pair((char *)((void *) t), 1);` | first classification | **Safe** | Unknown |
| `cg_pair((char * const) t, 1);` | first classification (H-U0 pre-test wants `* )`) | **Safe** | Unknown |
| `cg_pair((char *)(void *) t, r->code + 1);` | W44 (a later lowering) | **Safe** | Unknown |

For a chain over a still-bound `t`, rule 10u admitted
`cg_pair((char *)(void *) t, 1)` with the actual read as no place
(`call-instantiation` parity row, `new_admitted: true`).

## 2. What changed

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/legacy_cast_semantics.rs` | New `object_view`, `hides_a_place_decision`/`hides_a_place` (an object view of a place through any chain of object views, at a call actual or variadic tail; a superset of `hides_an_identity`), `read_by_later_routes_decision`, `later_route_keeps`, `may_hold_a_pointer_cast`, `Parser::statement_hides_a_place`, `Parser::unless_a_hidden_place`. `uncast_tokens` replaces a removed chain with its innermost operand and skips the chain's inner casts. H-U0 (`uncast_call_actuals`), rule 15z's `uncast_returned_call` and `returned_call_hides_a_place` use `hides_a_place` and the new pre-test. Hook H-U keeps the refusal (`uncast-hidden-kept`) where an unread hidden place is not removed, and sets `uncast_lowering` around its own lowering. Vector test module. |
| `crates/qcore-c-gateway/src/legacy_route_table.rs` | The statement fallback table's `ask` declines (probe state restored) an admission by every row but `uncast_value_statement` when the statement hides an unread place. |
| `crates/qcore-c-gateway/src/legacy_c.rs` | The same guard on the statement hooks after the table (14a/14b, 41, 72, 38k, 38j, 85, 111); the new parser field `uncast_lowering`. |
| `crates/qcore-c-gateway/src/legacy_probe_state.rs`, `tests/unit/legacy_probe_state.rs` | `uncast_lowering` classified (balanced around H-U's lowering, like `list_frames`); the pinned class list extended. |
| `crates/qcore-c-gateway/tests/fq70_uncast_later_lowerings.rs`, `tests/locks/fq70_uncast_later_lowerings.verdicts.lock` | Route-G controls (below), pinned by a verdict lock (15 cases, synced with `--rule 12h`). |
| `crates/qcore-c-gateway/tests/vectors/uncast_later_lowerings.vectors.json` | Single-source decision vectors: `hides_a_place` (80), `later_keeps` (8), `read_later` (24). |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Three never-Safe cases enrolled under rule 12h. |
| `proof/QCore/UncastLaterLowerings.lean`, `proof/AuditUncastLaterLowerings.lean`, `proof/QCore/Vectors/UncastLaterLoweringsVectors.lean` (generated), `proof/QCore.lean` (generated) | Lean parity. |
| `docs/agents/rules/12h.md`, `docs/agents/gateway.md` (generated) | Rule 12h amended. |

This is a behaviour change under `crates/qcore-c-gateway/src`: a soundness
repair. It only declines admissions or re-reads an actual as its place. It
never admits a statement that the base refused, except where a chain of
views at a call actual is now removed by H-U0, and the uncast call is then
classified (for example `q_free((char *)(void *) t)`, which was already
`Safe` at base).

### 2.1 The rule

1. **A chain of views is its place.** An object view (`byte-view`,
   `typed-view`, `punned-view`, `qualifier`, with no `volatile`/`_Atomic`
   result) whose operand is a chain of object views of a place hides that
   place. Each link keeps the identity
   (`QCore.CastSemantics.view_preserves_identity`), and the chain keeps it by
   induction (`chain_preserves_identity`).
2. **What the later routes read** (`read_by_later_routes_decision`):
   - a member-chain view at a call actual, through any chain (only W44's
     readers admit a member access actual, and FL-05 peels nested identity
     views);
   - a one-cast view at a variadic tail (rule 12g's tail reader);
   - a one-cast view of a plain name whose spelling `cast_place` reads (the
     lexical classifier reads it at `Borrowed`; it is no identity, so it is
     refused, at a custody position).

   Nothing else is read: a chain over a plain name, or a type group
   `cast_place` does not read.
3. **The guard.** A later route admits a statement whose Clang node holds a
   hidden place it does not read. That admission is declined, with a
   `later-route-declined` parity row. Hook H-U, asked last, then lowers the
   uncast statement, or keeps the refusal. A statement with no unique Clang
   node counts as hiding a place when it spells a pointer cast.

## 3. Lean

`QCore.UncastLaterLowerings` has 14 theorems, all audited `[propext]` or
axiom-free, with no `sorry`. The 6 generated vector theorems are
`decide`-checked:

- `chain_preserves_identity`: converting a pointer through any list of
  object views keeps its identity.
- `one_cast_is_a_hidden_place`: every one-cast site H-U0 removed before is
  still named.
- `a_chain_of_views_is_a_hidden_place`.
- `only_a_view_of_a_place_hides`.
- `a_chain_of_name_views_is_never_read_later`,
  `an_unreadable_name_view_is_unread`,
  `nothing_outside_the_actuals_is_read_later`.
- `a_hidden_place_is_never_admitted_later`: outside H-U's row, a guarded
  answer for a statement hiding a place is never an admission.
- `a_refusal_is_kept`, `nothing_hidden_is_the_identity`,
  `the_guard_only_removes_admissions`: the guard is at least as strict.
- `hu_never_lowers_a_kept_hidden_place`.

These are abstract rule theorems about the model. The Rust correspondence is
held by the shared vectors (constraint 28).

## 4. Controls

`tests/fq70_uncast_later_lowerings.rs` covers three groups:

- the four rows of section 1, plus two use-after-release rows behind an alias.
  These are not Safe at the tip. The two alias rows were `Unknown` at base too.
- seven live controls, which stay `Safe` at base and tip: H-U0's one cast,
  `(char * const) t` live, W44 with a cast actual, a nested call, a member
  view, and `q_free((char *)(void *) t)`.
- two leak controls, which stay not Safe.

Base figures come from the same test file run against a `git archive` of
`ab2109b6f` (`private/fq70/rows-base.log`). The adversarial cases
`view-chain-actual-after-release`, `view-chain-actual-later-lowering` and
`qualified-pointer-view-actual-after-release` are enrolled.

Whole gateway suite at the implementation (`cargo test -p qcore-c-gateway`):
371 test binaries, 5,275 passed, 0 failed. No pinned verdict, lock or
expectation moved. Two intermediate designs did move pins: they declined
every hidden place, including the member views FL-05 reads
(`fl_05_typed_actual_cast_sizeof`, `indirect_access_sole_residuals_r3`) and
the tail views 12g reads (`gapo_return_correctness` 15y). Those designs were
narrowed to the read/unread split above.

## 5. Production measurement

The production route is `quirin-audit prepare --revision
da48bebbd878116853252914d9766491449e770f --run --fb-plugin`, main's pin.

Both runs used a fresh worktree-private preparation, with `providers/package.py
checkers` run first, `--clang`/`--clangxx` set to LLVM 21, and one audit slot.
They used two release binaries:

- base: built from a `git archive` of `ab2109b6f`, sha256 `509e112c06b62958…`,
  run 06:17Z to 07:49Z;
- tip: built from `1e6bb638c`, sha256 `9a4b5db3ae03408e…`, run 07:51Z to
  10:28Z, sharing the host with other cards.

| | Functions | Safe | Pending | Unknown | Unsafe |
|---|---:|---:|---:|---:|---:|
| base | 4,634 | 920 | 52 | 3,625 | 37 |
| tip | 4,634 | 920 | 52 | 3,625 | 37 |

**No row moved.** All 4,634 functions keep the same verdict and the same
diagnostic multiset, compared function by function
(`resource-diagnostics.json`, sha256 `11cc23a3…` base and `52ba08f5…` tip).

A lexical census of the measured tree's `src/` and `plugins/` sources agrees.
It finds no chain of object-pointer casts at all. It finds one
trailing-qualifier pointer view at a call actual:
`plugins/filter_geoip2/geoip2.c:253`,
`MMDB_aget_value(…, (const char *const *const)path)`. Its function is
non-Safe at base and tip.

The `QCORE_TYPED_PATH_PARITY` stream does not count the guard's
declines on this route. It was requested, but the multi-process `--fb-plugin`
route wrote only 2.3k partial rows, and none of them is a `cast-semantics-value`
row on either binary. The pinned `eight-home` corpus route was not run: its
inputs are not on this host.

So the repair is a soundness fix that does not bind in the measured production
code. The controls of section 4 show where it binds.

## 6. What stays open

- `GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS`: discharged and retired.
- New `FQ70-VIEW-CHAIN-PRECISION`: hook H-U (value positions) removes one
  cast over a plain name only, so a chain of views over a still-bound name
  (`cg_pair((char *)(void *) t, 1); q_free(t);`) stays `Unknown` (it was
  `Unknown` at base too). Removing the chain at value positions is sound by
  `chain_preserves_identity`, but it is a precision extension.
- New `FQ70-RETURN-FALLBACK-HIDDEN-PLACES`: the return position's fallbacks
  (10s, 10u, 10y, 10z, 11g, 11i, 11u, 12f) are not guarded. Rule 15z guards
  W4, B01, W45-K and 12i only. Not measured.
- New `FQ70-FIRST-CLASSIFICATION-NO-NODE`: H-U0 keeps the first
  classification when the statement has no unique Clang node. The later
  guard counts such a statement as hiding a place, but H-U0 does not.

## 7. Findings

- The follow-up's example (`(void *) t` read as no place by W44) no longer
  holds: rule 12y's `cast_place` reads it. The real residue was:
  - chains, which H-U0 itself missed at the first classification;
  - `(T * const)` spellings, which H-U0's `* )` pre-test skipped;
  - chains in later routes, through W44 and 10u.
- `may_hold_a_pointer_cast` replaces the `* )` pre-test in rule 15z's
  `returned_call_hides_a_place` too.

## 8. Files likely to conflict

`crates/qcore-c-gateway/src/legacy_c.rs` (the `expression_statement` tail and
the parser struct), `legacy_cast_semantics.rs`, `legacy_route_table.rs`,
`legacy_probe_state.rs` and its unit test, `adversarial_never_safe.json`,
`rule_entry_points.rs`, `docs/agents/rules/12h.md`, and the generated
`proof/QCore.lean`, `docs/agents/gateway.md` and `docs/reports/INDEX.md`.

## 9. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base ab2109b6f
--out private/gate2` at `31fb550e2` (scoped; never `--full`). Overall exit 1,
from `fmt` only: the reformatted control tables were whitespace inside a test.
They were fixed by `902898d05`, and `cargo fmt --all -- --check` then exited 0.
Record: [gate.json](gate.json).

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 1, then 0 at `902898d05` | — |
| clippy (`--all-targets -D warnings`) | 0 | — |
| lean (`check_lean_audits.py`, whole project) | 0 | 694 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests |
| rust-suite (`run_test_binaries.py`) | 0 | 802 units, 11,524 passed, 0 failed, 27 ignored (4,059 s) |
| probe reevaluation_probe / reevaluation_followup | 0 / 0 | — |

An earlier attempt at `1d997cc2e` (`private/gate`) found the missing verdict
lock for the new suite (python: 3 failures in `test_gateway_verdicts`), and
was stopped. The lock was added in `31fb550e2`.

Also run:

- `gate_lean.py --module QCore.UncastLaterLowerings --module
  QCore.Vectors.UncastLaterLoweringsVectors --audit
  AuditUncastLaterLowerings.lean`: exit 0, 1 audit, 19 theorems, `[propext]`
  or no axioms.
- `cargo test -p qcore-c-gateway` at `1e6bb638c`: exit 0, 371 binaries,
  5,275 passed.
- Windows-target `cargo clippy -p qcore-c-gateway --all-targets --target
  x86_64-pc-windows-msvc -- -D warnings`: exit 0.
- `gateway_verdicts.py check --base ab2109b6f`: exit 0.
- The LLP64 fixture scan over the new test and the adversarial fixture: 0
  counted, 0 found.
- `apply_amendments.py --check`: exit 0.
- `check_report_hygiene.py`: exit 0.

Logs are under `private/fq70/` and `private/gate2/` in the worktree.
