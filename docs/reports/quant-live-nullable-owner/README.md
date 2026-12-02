# QUANT-LIVE-NULLABLE-OWNER

Source: the ATS2 composable-contracts review (2026-12-01,
[supplied text](../../reviews/ats2-composable-contracts-2026-12-01/supplied/Quirin_ATS2_Composable_Contracts_EN.md)
§3, "Agreement between properties"; [review record](../../reviews/ats2-composable-contracts-2026-12-01/README.md)).
Base `af33ab17f` (r108) with the review branch `b19d4e728` merged (records
only). Commits: probe `ea6962bf3`, prediction `fa9c7feba`, semantic
`9d6e31fa9` (the measured tip).

## The claim, checked against the code

Confirmed. Language specification §L07.4 read `quant live #B;` against
`resource_owned(B, nonnull)`; contract specification C09.3 said an in-force
`resource_owned` parameter suffices, and `check_live_backing`
(`crates/qcore-contract/src/deref_parts.rs`) matched `Owned { .. }`, so
`resource_owned(B, nullable)` backed the part. It was the only liveness
binder that did: `quant live #result` needs `resource_return_owned(nonnull)`
(`contract_constructed_state.rs`), the hand-off binder and a handed member
path need `resource_owned(P, nonnull)` (`contract_handoff.rs`,
`contract_member_path.rs`), a `#result` holder needs a non-NULL result
(`contract_retained_by.rs`), and resource v1 refuses a bare formal
`quant live #p;` (`quant-live-result-shape`).

## Probe (`ea6962bf3`)

Every reader of the bounds clause `BoundsClause::Live`: `check_live_backing`
(the route gate), `states_live` and `canonical_digests` (the selection
record), `for_bounds` (removes it before the bounds consumer),
`body_evidence::clause_kind` (coverage only) and the loader's duplicate
check. The null property reads the existence part alone; custody reads
resource v1 alone. No route reads the liveness part as a fact.

Pinned:

* `crates/qcore-contract/tests/deref_parts.rs`: the gate as found admitted
  `resource_owned(p, nullable)` (`"take: quant live #p backed by
  resource_owned at position 0"`).
* `crates/qcore-c-gateway/tests/deref_parts_null.rs` (real Clang AST): three
  callees declared `resource_owned(s, nullable)` with and without
  `quant live #s;`, dereferencing on every path (`raw`), on the non-NULL
  branch (`guarded`) and on the NULL branch (`null_branch`); callers pass
  NULL (`pass_null`) and a live stack object (`pass_live`). The null rows
  are byte-identical with and without the part: `raw` Safe only under its
  inferred `quant null-deref #s` precondition, `guarded` Safe by its test,
  `null_branch` Unknown (`null-violation-reachability-unresolved`),
  `pass_null` Unsafe (the fixture's validated violation of `raw`'s inferred
  precondition, not an upstream defect), `pass_live` Safe (`address`).
* Census: no provider contract, profile or other tracked `.qv` text states a
  bare formal `quant live #B;` or `quant deref #B;` (`git ls-files`,
  `third_party/` excluded: only tests, Rust doc comments, two Lean models
  and specification prose). So no declaration on any route paired the part
  with a nullable owner.

**Finding.** No route turned a NULL nullable owner into a Safe dereference
or liveness claim: the part is never read as a fact, and the existence part
(the only one the null property reads) demands non-NULL at every caller. The
gap was the published one: an admitted route's selection record listed the
part as "backed by resource_owned", a restatement custody does not make on
the NULL branch.

## Definition chosen: unconditional liveness

`quant live #B;` means the identity behind every actual is live; NULL names
no identity and fails it (`QCore.DerefDecomposition.Ptr.live .null = false`,
already the model's reading). This matches C04.2 (a nullable owner's NULL
branch owes no live resource, so it cannot back an unconditional part), the
null property (the shorthand's existence part already demands non-NULL), and
every other liveness binder. The guarded reading, live on the non-NULL
branch, is exactly what `resource_owned(B, nullable)` already gives custody;
no clause restates it. Fail-closed settles the choice: the unconditional
reading only refuses where the guarded one would admit.

## Changes

* Gate: `check_live_backing` backs the part only at
  `Owned { nullable: false }`; a nullable owner refuses the route
  (`quant-live-nullable-owner: ... state resource_owned(B, nonnull) or drop
  the part`); the backed line now reads `backed by resource_owned(nonnull)`.
  Other modes keep `quant-live-contradicts-custody`.
* Specifications: §L07.4 table row, C09.3 decomposition table row, G05d
  side condition, all saying unconditional / `resource_owned(B, nonnull)` /
  `quant-live-nullable-owner`.
* Rule **14q amended in place** (no new id; 129 not used): the part is
  unconditional and passes a route only at `resource_owned(B, nonnull)`;
  **do not** back it with a nullable owner.
* Lean: `QCore.QuantLiveNullableOwner` (audited in
  `proof/AuditQuantLiveNullableOwner.lean`; axioms at most `propext`):
  `ownerAdmits` (C04.2's admission at each nullability), `backs` (the gate),
  `backs_iff_admission_entails_liveness` (the gate is exact: a position
  backs the part iff every actual it admits is live), `a_backed_part_holds`,
  `a_nullable_owner_admits_a_non_live_actual`,
  `a_nullable_owner_is_live_on_the_non_null_branch` (the guarded reading),
  and `vectors` (both owners, a NULL caller and a live-object caller),
  matching `a_nullable_owner_does_not_back_a_liveness_part` and
  `a_liveness_part_over_a_nullable_owner_moves_no_null_row_and_is_refused`.
* Tests (in existing binaries): the contract test now checks both levels
  (`quant live #p;`, `quant deref #p;`) at both nullabilities plus three
  other modes; the gateway test checks the gate refuses the fixture's
  declaration set and keeps the probe's null rows.

## Measurement

Each side from its own `git archive` tree and release `quirin-audit`
([scripts/run.sh](scripts/run.sh): a `build` slot, then each route in an
`audit` slot; `opt-in-current.sh` and `system.sh` from
FB-RETRY-OR6-ELEMENT-IDENTITY, the `opt_in_providers.py` path moved to its
archive location; `totals.py`, `moved.py`, `changed_rows.py` unchanged),
over this host's Fluent Bit 046accf6 preparation
(`private/fb-046accf6`, read-only). Raw outputs stay in `private/m/`.

| Route | Base `af33ab17f` Safe/Pending/Unknown/Unsafe | Tip `9d6e31fa9` | Moved rows | Changed leaves |
|---|---|---|---|---|
| opt-in current (`--monkey-linked`, 181 units), exit 0 both | 1217/2/3578/7 | 1217/2/3578/7 | none | none |
| fluent-bit-system (eight-home link map, null and outer projections on), exit 0 both | 120/0/324/4; null 86+125 Safe / 243 Unknown / 0 Unsafe of 454 | 120/0/324/4; null summary byte-identical | none | none |

Prediction (`PREDICTION.md`: none on system, slice and corpus; none on the
opt-in current route) against measured: exact. No Unknown -> Safe and no
Safe -> Unknown move; the census explains why (no declaration in force
states the part).

Digests (SHA-256): base binary `c4ce30c6db6be584e9e29db22fb43dfe6ffd4a5fce20a4aa9537a2eeb13aee87`,
tip binary `8630fb53c97964920a51ea51b0f5d7e93d6749a6d28626f884db08bde56c95a5`;
opt-in reports base `877eb7fefa1dd8b0abcb50c68042b2bdd8436b8e76d1cb8186d44333ae938821`,
tip `cbef531940e30f10515a64f9c3fc899c2ec6cefc6704fef2233db5822ea90374`; system reports base
`10bd001e3a3511a68094be8ff070cab59f99d096db60dbcbcb8625099228b1a2`, tip
`0d9450840a59917e84419ff15fbdb99884926637dc76cf2e13d17b4350fdff5c`
(the files differ, but `moved.py` and `changed_rows.py` find no row whose
status or leaf multiset differs).

Pinned routes (`quirin-audit measure --declared`) cannot run on this host
(their prepared inputs are absent); nothing was fabricated for them.

## Gate

`python3 scripts/gate_scope.py --base af33ab17f` on `3040873fc` (through
`private/toolchain/env.sh`; [gate.json](gate.json)), exit 0, 8 steps: the
whole Rust suite (the diff reaches `qcore-contract` whole), 731 units, 10618
passed, 0 failed, 24 ignored; fmt and Clippy 0; both reevaluation examples 0;
Lean all (a proof root changed), 558 audits; Python suite 834 tests, ok.
The first run (on `9d6e31fa9` plus the uncommitted report) failed only the
Python suite's `test_real_repository_passes_hygiene_and_index_checks`: the
new report directory was not yet in `docs/reports/INDEX.md`;
`scripts/build_docs_index.py` fixed it. LLP64 fixture scan over the changed
test files: 0 found, exit 0. After the gate only this report and its
amendments changed (system-route figures).

## Follow-ons

* `QUANT-LIVE-CUSTODY-READING` stays open, amended: its discharge (a custody
  reading of the part, or recording the checked restatement as permanent)
  now concerns the non-NULL owner only.
* No new follow-up: no declaration uses the form, and the guarded reading
  needs no clause.
