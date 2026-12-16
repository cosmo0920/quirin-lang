# FQ-65: RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED

Card FQ-65 of the rolling follow-up queue (Batch N, triaged by
[FT-1](../ft-1-followup-triage/README.md): effort S, area gateway, no
dependency). Base `04699617c`. Gateway rule
[10b](../../agents/gateway.md#constraint-10b); no new rule id. Source of the
follow-up:
[STABILITY-REEVAL-2](../archive/language-and-tooling/stability-reeval-2/README.md).

## Prediction (committed before the census was measured)

The census is a measurement behind an off-by-default feature, so it moves no
verdict by construction. What it is predicted to show over the production
`--fb-plugin` route at main's Fluent Bit pin `da48bebb`:

1. `contained`, `field_links` and `conditional_replacements` are the blocker at
   **zero** reached gates. Nothing in the earlier censuses reached them, and the
   shapes that set those maps (container stores, admitted field stores, pending
   conditional replacements) are not ones the conditional-release route sees.
2. `nullable_site` holds at **every** reached gate, as it did at all 14 in the
   wave-35 and JOINED-PROVENANCE-CALL-FRAMES censuses, so no gate has an empty
   blocker set and no conditional release settles.
3. Repairing naming alone (CALL-FRAMES) settles nothing: every gate the facts
   name is still blocked by `nullable_site`
   (`QCore.ReleaseSitePremises.naming_alone_cannot_settle_a_nullable_site`).

The rest of this report is written after the measurement. §2 scores the
prediction: (1) and (3) held, (2) did not.

**Increment.** `release_site`'s seven-way site-premise disjunction is split out
into `site_premise_blockers`, which evaluates every premise and returns the
refusing ones in the conjunction's order. `release_site` refuses exactly when
that list is non-empty, so no decision changes. A parity test checks this
against the old conjunction at all 2^7 gates and at an absent facts entry. A
census behind the off-by-default cargo feature `release-premise-census`
(`QCORE_RELEASE_PREMISES`) records the whole blocker set at every reached gate.
Direct `release_site` controls on a hand-built `AbstractState` now cover all
seven premises. That includes `contained`, `field_links` and
`conditional_replacements`, which no corpus path reaches. Lean:
`QCore.ReleaseSitePremises` (9 theorems), bound to Rust by
`release_site_premises.vectors.json` (30 + 63 rows). The seven-way census over
main's production `--fb-plugin` route at Fluent Bit `da48bebb` reads **2,041
reached gates, 35 distinct (function, site, source) triples, 0 settled**. The
three never-instrumented premises block **0** gates.

## 1. What changed

| file | change |
|---|---|
| `crates/qcore-c-gateway/src/legacy_joined_provenance.rs` | `SitePremise` (7 variants, census names), `site_premise_blockers`. `release_site` calls it; the census hooks sit behind the feature: `record` in `release_site`, and `enter` in `derive` to label visits with the function. The two test modules are declared here. |
| `crates/qcore-c-gateway/src/release_premise_census.rs` (new) | The census sink, on the `provenance_rounds` pattern. It is a JSON-lines stream, silent when it cannot write, and it reads nothing back. |
| `crates/qcore-c-gateway/Cargo.toml`, `src/lib.rs` | The `release-premise-census` feature. Its variable is registered in `census_sink_variables`, so a census run forces one job. The `census_sink_inventory` guard skips the file when the feature is off. `vec_init_then_push` is allowed for a build with only this feature. |
| `crates/qcore-c-gateway/tests/unit/release_site_premises.rs` (new) | 10 tests: the positive control; `a_contained_site_is_refused`, `a_field_linked_site_is_refused` and `a_conditionally_replaced_site_is_refused` (the discharge's three); the other four premises each alone; an absent facts entry; the census spellings; the vector binding; agreement between census and decision at all 128 gates; parity with the original conjunction. |
| `crates/qcore-c-gateway/tests/vectors/release_site_premises.vectors.json` (new) | `settles` (30 rows: the all-pass gate, the 7 single-condition gates, the 21 two-condition gates and the all-refusing gate) and `blocks` (63 rows), written by `scripts/write_vectors.py`. |
| `proof/QCore/ReleaseSitePremises.lean`, `proof/AuditReleaseSitePremises.lean`, generated `proof/QCore/Vectors/ReleaseSitePremisesVectors.lean`, `proof/QCore.lean` | The Lean model and its audit. |

The change under `crates/*/src` is a **behaviour-preserving extraction**. Each
premise test reads the state and nothing else. Evaluating all seven instead of
short-circuiting therefore changes no answer
(`the_split_reproduces_the_original_conjunction`). With the feature off, the
census code does not exist in the build. The rule 10b text states no census, so
`docs/agents/rules/10b.md` is unchanged.

**Theorems** (`QCore.ReleaseSitePremises`; no `sorry`, no project axioms,
`propext` only):

- `settles_iff_no_blocker`: the release settles iff the blocker list is empty.
- `each_premise_alone_refuses`: any one condition that holds refuses. The
  decision is fail-closed in all seven arms.
- `settling_passes_every_premise`: a settled release discharges all seven.
- `mem_blockers_iff`: the census lists exactly the conditions that hold.
- `blockers_length_le`: the census lists at most 7 premises.
- `three_way_census_is_insufficient`: for each of `contained`, `field_links` and
  `conditional_replacements`, some gate passes the three counted premises, has
  that premise as its sole blocker, and is refused.
- `a_single_condition_is_the_sole_blocker`: every single-condition gate is
  attributed to its own premise.
- `naming_alone_cannot_settle_a_nullable_site`: the follow-up's CALL-FRAMES
  prediction.
- `the_all_pass_gate_settles`.

The generated `settles_vectors_hold`/`_count` and `blocks_vectors_hold`/`_count`
complete the 13 `#print axioms` lines of the audit. A `decide` over all 128
gates exceeds Lean's default recursion depth, so exhaustiveness is the theorem
`settles_iff_no_blocker` on the Lean side and the 128-gate tests on the Rust
side, not a vector table.

## 2. The seven-way census

The audit binary is `quirin-audit` at `d159ac440`, built `--release` with
`qcore-c-gateway/release-premise-census` (sha256 `ce88daa9…2583`). It ran
`quirin-audit prepare --revision da48bebbd878116853252914d9766491449e770f --run --fb-plugin`
over a fresh worktree-private preparation, with checkers installed first. Census
runs force one job, so this took 2 h 21 min. The route reads 283 units and 3,654
functions: 820 Safe, 44 Pending, 2,763 Unknown and 27 provisional Unsafe. No
baseline at `da48bebb` existed to compare against, so these figures are
recorded but not differenced. The census cannot move them: it is written after
the decision and nothing reads it. Artifacts: `artifacts/census-da48bebb.json`
(the summary `scripts/census.py` prints) and
`artifacts/release-premises-da48bebb.jsonl.gz`, the raw stream (sha256 of the
uncompressed stream `e6b46958…54a4`).

| premise | gates blocked (of 2,041) | distinct triples (of 35) |
|---|---:|---:|
| `not_named_by_facts` | 1,218 | 19 |
| `not_live` | 319 | 5 |
| `nullable_site` | 2,023 | 35 |
| `unresolved_effect` | 1,730 | 33 |
| `contained` | **0** | **0** |
| `field_links` | **0** | **0** |
| `conditional_replacements` | **0** | **0** |
| every premise passes (settles) | **0** | — |

Blocker sets: `nullable_site+unresolved_effect` 709;
`not_named_by_facts+nullable_site+unresolved_effect` 706;
`not_named_by_facts+not_live+nullable_site+unresolved_effect` 297;
`not_named_by_facts+nullable_site` 175; `nullable_site` alone 114;
`not_named_by_facts+not_live+nullable_site` 22;
`not_named_by_facts+unresolved_effect` 18.

**Scoring the prediction.**

1. **Held.** `contained`, `field_links` and `conditional_replacements` block no
   gate. This census can now *say* so. A future census that sees one of them
   will attribute it, and will not fold it into naming.
2. **Did not hold.** `nullable_site` is no longer universal *per gate*: 18
   visits (`pack_record`, site 0, `buf`) are blocked by
   `not_named_by_facts+unresolved_effect` without it. It still holds at some
   visit of every one of the 35 triples. Wave 35's "14/14" was a 185-unit
   corpus figure. It does not carry over to the 283-unit production route.
3. **Held.** Every gate the facts name (823) is still blocked by
   `nullable_site`. So naming repairs alone settle nothing here.

**The JOINED-PROVENANCE-RELEASE-NULLABLE counterfactual, re-measured.** 114
visits are blocked by `nullable_site` alone, at 3 triples: `cb_es_flush` site 2
`c`, `put_blob_object` site 2 `c`, and `upload_data` site 0 `auth`. Each of
those triples is also reached with `nullable_site+unresolved_effect`. Relaxing
the nullable premise alone would therefore settle the release only on the paths
that carry no unresolved effect. This is a measurement for that follow-up's
decision, not a proposal. Invariant 1 still constrains its direction.

## 3. What stays open

Nothing of this follow-up. Its discharge was a seven-way census at the next
gateway arbiter, plus a direct `release_site` test per uncounted premise. The
census is now a standing feature that any arbiter can enable. It is published
here over main's production route, and the three tests (plus four more) are in
place. `JOINED-PROVENANCE-RELEASE-NULLABLE` stands and is not this card's.

**Findings.** None outside scope. The census labels a visit with the function
whose provenance the thread derived last. `refused_test::tie_facts` also calls
`derive`, on a CFG of the same function, so the label is unaffected.

**Files likely to conflict.** `crates/qcore-c-gateway/src/legacy_joined_provenance.rs`
(around `release_site`, and the module declarations at the top),
`crates/qcore-c-gateway/src/lib.rs` (`census_sink_variables` and its inventory
guard), `crates/qcore-c-gateway/Cargo.toml` (`[features]`), and the generated
`proof/QCore.lean`, `docs/reports/INDEX.md` and `README.md`.

## 4. Gate

Scoped card gate on `f3df92cc9` (the implementation and parity commits plus the
report skeleton; the later commit adds only the census artifacts and records):
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 04699617c --out private/gate`,
**exit 0, 9 of 9 steps passed** (worktree-private log directory `private/gate/`).

| step | exit | counts |
|---|---:|---|
| submodules, provider-lock | 0 / 0 | 1 submodule |
| fmt, clippy (`--all-targets -D warnings`) | 0 / 0 | |
| lean (all; `proof/QCore.lean` changed) | 0 | 694 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests |
| rust-suite | 0 | 11,528 passed, 0 failed, 27 ignored, 847 summaries (6 h 14 min, most of it spent queued behind this card's own census audit) |
| reevaluation_probe, reevaluation_followup | 0 / 0 | |

Outside the gate, on the same tree:

- `cargo clippy -p qcore-c-gateway --all-targets [--features release-premise-census] -- -D warnings`: exit 0 / 0.
- `cargo test -p qcore-c-gateway --features indirect-census[,release-premise-census] --lib` (filtered to `census_sink_inventory release_site_premises`): exit 0 / 0, 1 and 10 passed.
- `cargo clippy --target x86_64-pc-windows-msvc -p qcore-c-gateway --all-targets -- -D warnings`: exit 0.
- `gate_lean.py` on the new module and its audit: exit 0, 13 `#print axioms`, `propext` only.
- `gen_decision_vectors.py --check`: exit 0.
- LLP64 scan over the diff: 0 counted, 0 found (no C fixture text).
- `apply_amendments.py --check`: exit 0.
- `check_report_hygiene.py`: exit 0.

## 5. Reproduction

```sh
python3 docs/reports/fq-65-release-site-premises-partially-instrume/scripts/write_vectors.py .
cargo build --release -p qcore-audit --bin quirin-audit --features qcore-c-gateway/release-premise-census
python3 providers/package.py checkers
QCORE_RELEASE_PREMISES=<out>.jsonl target/release/quirin-audit prepare \
  --output <prep> --fluent-bit <fluent-bit checkout> \
  --revision da48bebbd878116853252914d9766491449e770f \
  --clang /usr/lib/llvm-21/bin/clang --clangxx /usr/lib/llvm-21/bin/clang++ --run --fb-plugin
python3 docs/reports/fq-65-release-site-premises-partially-instrume/scripts/census.py <out>.jsonl
```
