# FQ-58: CG22-CALLBACK-OPEN-ACTUALS

This card covers matrix follow-up `CG22-CALLBACK-OPEN-ACTUALS`. It was
registered by CG22-CALLBACK-REGISTRY-CONTRACT and triaged by FT-3 (Batch M,
effort S, area gateway). USER DIRECTION 2026-12-13: one card per remaining
named follow-up. Base `3c96189ec`. Gateway rule **11p** (amended), rule 57's
null default (used, unchanged), Lean module `QCore.CompatibleFunctionCast`.

## Increment

**FQ-58 (gateway rule 11p amended; librdkafka contract re-stated).** The
follow-up named three kinds of `callback-undecided` leaf that rule 11p's
resolution left open. This card closes two of them, each with a stated rule
and a control. The third kind, a formal, stays open by design.

- **A declared null default.** `rd_kafka_topic_partition_list_sort(list,
  NULL, NULL)` left 6 leaves. Its body substitutes its own comparator for a
  NULL `cmp` (`rdkafka_partition.c:3669-3670` at `66910c10`). That default
  only reads two elements' topic and partition and ignores `opaque`
  (`:3440-3444`, `:3396-3404`). The declaration now states
  `resource_callback_invoked_or_default(cmp, _, _, opaque)`, with those lines
  cited in the module. This is the null default card OPENSSL-PEM-CALLBACK-ARM
  added (rule 57, C04.19): a null pointer constant `cmp` invokes no caller
  function. Every other actual is decided as before.
- **A compatible-function-type `BitCast`.** `pthread_once` over a K&R
  routine left 2 leaves. Clang inserts an implicit `BitCast` from `void
  (*)()` to `void (*)(void)` above the decay. The new
  `compatible_function_cast.rs` reads that cast as its designator only when
  Clang's AST shows the two types are compatible (C11 6.7.6.3p15):
  - the destination is `R (*)(void)`;
  - the source is `R (*)()` with the same return type;
  - the unit defines the function;
  - every file-scope declaration of the function is `R ()` or `R (void)`.

  Every other cast keeps rule 11p's refusal.
- **A formal** (chunkio's `qsort_stream` `compar`, `rd_list_new`'s
  `free_cb`) stays an open set. The follow-up already called these correct
  refusals. No sound rule closes a set the caller supplies.

The new locked suite `cg22_callback_open_actuals` has 29 cases. Its controls
are:

- the same declaration without the default;
- a null local, a formal and an external comparator;
- a K&R routine with no definition in the unit;
- a later definition with a parameter;
- an explicit cast.

Each control stays non-Safe. No existing lock or pinned expectation moved in
the targeted runs. The follow-up is retired.

## 1. Re-verification

`git log --oneline 3c96189ec --grep CG22-CALLBACK-OPEN-ACTUALS` is empty.
At base, the follow-up still describes the code:

- `indirect_calls.rs`'s `Reader::value` maps every implicit cast but the
  decay, `NoOp`, `LValueToRValue` and `NullToPointer` to
  `Open::Unread("implicit …")`;
- `topic_partition.qv` states `resource_callback_invoked(cmp, _, _, opaque)`,
  with no default.

The CG22 report's AFTER corpus names the 10 leaves
(`artifacts/reasons-a5-corpus.json`): 6 are `null pointer constant`, 2 are
`formal` and 2 are `unread form implicit BitCast`. The vocabulary for a null
default already existed (`resource_callback_invoked_or_default`, card
OPENSSL-PEM-CALLBACK-ARM, which landed after the follow-up was registered), so
that half needed only the contract and its citation. The entry has no
`depends_on`.

## 2. What changed, file by file

- `providers/qcore-provider-librdkafka/contracts/librdkafka/topic_partition.qv`:
  the invocation clause becomes `resource_callback_invoked_or_default(cmp, _,
  _, opaque)`. A new comment section, "The declared null default", cites the
  substitution (`:3669-3670`), the default comparator (`:3440-3444`) and the
  function it calls (`:3396-3404`), all at `66910c10`. It also lists the
  `(list, NULL, NULL)` call sites. Rule 13y still withdraws the declaration
  in its defining unit (no body check establishes a null default), and rule
  15w forwards no formal to it.
- `providers/qcore-provider-librdkafka/contract-inventory.lock`,
  `contracts.json`: the module digest `1866a711…` → `3d63e90b…`, written by
  `providers/contracts.py sync`. The clause count is unchanged.
  `contract-load-path.json` and the resource view are unchanged.
- `providers/qcore-provider-librdkafka/contracts.lock`: the one entry
  `rd_kafka_topic_partition_list_sort` is re-pinned (`contract_sha256`
  `c80a514b…` → `70545926…`). `quirin-audit pin --crate
  qcore-provider-librdkafka --function rd_kafka_topic_partition_list_sort`
  ran at `046accf6`, `1a9b0d532`, `26af7778` and `66910c10`, all of which
  are the entry's earlier review revisions. Each run reported 258 pinned. The
  site digests are unchanged, and no other entry changed.
- `crates/qcore-c-gateway/src/compatible_function_cast.rs` (new): the type
  spelling classes (`CastType`, `pointer_class`, `function_class`), the
  file-scope declaration facts (`FunctionFacts`, `collect`), the decision
  `admits` and the AST reader `compatible_designator`. It also holds the
  unit tests, including the vector binding.
- `crates/qcore-c-gateway/src/indirect_calls.rs`: `TableFacts` keeps
  `functions` (collected from every top-level declaration).
  `Reader::value`'s `BitCast` arm asks `compatible_designator`. A refusal is
  still `unread form implicit BitCast`, byte for byte.
- `crates/qcore-c-gateway/src/lib.rs`: registers the module.
- `crates/qcore-c-gateway/tests/vectors/compatible_function_cast.vectors.json`
  (new), with the generated `proof/QCore/Vectors/CompatibleFunctionCastVectors.lean`.
- `proof/QCore/CompatibleFunctionCast.lean`, `proof/AuditCompatibleFunctionCast.lean`
  (new). `proof/QCore.lean` was regenerated by `gen_lean_roots.py`.
- `crates/qcore-c-gateway/tests/cg22_callback_open_actuals.rs` and
  `tests/locks/cg22_callback_open_actuals.verdicts.lock` (new; 29 cases).
- `docs/agents/rules/11p.md`: the summary and an amendment paragraph. The
  "do not" list now excepts the compatible `BitCast`. `docs/agents/gateway.md`
  and `docs/agents/README.md` were regenerated.

The change under `crates/*/src` is a behaviour change by design. It is
confined to the `BitCast` arm, which before this card always refused.

## 3. Lean parity

`QCore.CompatibleFunctionCast` states C11 6.7.6.3p15's parameter clauses
over numbered types, with the default argument promotions as a parameter
`promote`. It proves nine theorems:

| theorem | states |
| --- | --- |
| `admitted_only_from_unprototyped_to_void` | `admitCast` holds only for destination `zeroParamProto`, source `noProto`, the same return type, a definition, and every declaration empty |
| `an_empty_declaration_is_compatible` | a declaration `R ()` (definition or not) or `R (void)` is compatible with `R (void)` |
| `an_admitted_cast_is_between_compatible_types` | an admitted cast's destination is compatible with every declaration of the function, and one of them is a definition |
| `a_definition_with_a_parameter_is_incompatible` | `void f(a) int a; {…}` is not compatible with `void (void)` |
| `a_declaration_with_a_parameter_is_refused` | the admission refuses that declaration, for every source class |
| `a_cast_adds_no_candidate` | an admitted cast resolves to exactly its operand's set |
| `a_refused_cast_stays_open` | a refused cast is an open set |
| `a_refused_cast_is_unknown` | so rule 11p's join (`QCore.IndirectCalls.joinOver`) is `Unknown` |
| `the_pthread_once_shape_resolves` | `pthread_once(&o, mk_set_up_tls_keys)` over the K&R definition resolves to the function (non-vacuity) |

The model's compatibility reads an ellipsis beside an identifier list as
incompatible. That is never weaker than the standard. The generated
`cast_admission_vectors_hold` and `cast_admission_vectors_count` bind
`admitCast` to the 10 vector rows. The Rust test
`compatible_function_cast::tests::decision_vectors_hold` checks each row two
ways: against `admits`, and against `compatible_designator` over a synthetic
`pthread_once` actual with those facts. As standing constraint 28 says,
faithful Clang type and declaration extraction and the Rust-to-Lean
correspondence are review premises.

The null-default half adds no rule. It uses `QCore.CallbackLiteralPremise`'s
null-default theorems (`a_null_callback_under_the_default_invokes_nothing`,
`without_the_default_a_null_callback_refuses`,
`a_non_null_callback_is_decided_as_before`) unchanged.

## 4. Verdict movement

Measured on the new suite (`private/fq58/suite.log`, `lock-sync.log`):

| fixture | with this card | at base |
| --- | --- | --- |
| `sort_null`, `sort_zero` (production declaration) | `Safe` | `callback-undecided` (null pointer constant): the `sort_without_default/*` rows reproduce the base declaration |
| `sort_identity` | `Safe` | `Safe` |
| `sort_null_local`, `sort_formal` | `callback-undecided` | the same |
| `sort_external` | `callback-uncontracted` | the same |
| `once_knr`, `once_knr_address`, `once_redeclared`, `once_prototyped` | `Safe` | `callback-undecided` (`unread form implicit BitCast`, the leaf CG22's corpus recorded; derived from the base code path, not run on a base binary) |
| `once_proto` | `Safe` | `Safe` (no cast) |
| `once_external` (no definition), `once_late` (later `void (int)` definition) | `callback-undecided` (`unread form implicit BitCast`) | the same |
| `once_formal` | `callback-undecided` (formal) | the same |
| `once_cast` (explicit cast) | `Unknown` (the return expression's own gate) | the same |
| `call_local` (`void (*f)(void) = knr_identity; f();`) | `Unknown` (indirect memory access) | the same |

Every existing lock (`gateway_verdicts.py check --base 3c96189ec`: 32 locks,
OK) and the 14 targeted callback and indirect-call suites pass unchanged. No
Unknown → Safe move occurs outside the new suite's fixtures.

**Corpus.** Not run on this card. The audit queue was busy, and the brief
asks for a unit-level reproduction. The prediction is committed in
[PREDICTION.md](PREDICTION.md): no status move on any route. The 6 null
leaves are expected to leave. The 2 K&R leaves (`mk_http_thread_initialize_tls_once`,
`mk_set_up_tls_keys`, and on system and slice `flb_engine_evl_init_private`
and `flb_init_env`) are expected to trade for the candidate's own reason,
because each routine creates thread-local keys and so is not the identity.
The integrator's landing measure is the arbiter.

## 5. What stays open

- **Formals** (2 leaves). These are correct refusals. A formal's value is
  the caller's, and closing it needs an interprocedural rule. Rule 15w
  already forwards a formal to a declared invocation where the caller's own
  declaration states it, and these two callers state none. Nothing is
  registered: the follow-up itself records them as correct.
- **A K&R definition with parameters**, or a destination with parameters,
  needs the default argument promotions of each identifier's declared type
  (6.7.6.3p15's second clause). No measured leaf needs it, so it is not
  registered.

## 6. Findings

- The K&R reading also applies to rule 11p's rewrite (a local initialised
  with an admitted designator). The `call_local` fixture shows the call
  still refuses, at the indirect-access gate. The rewrite needs the local's
  every other reference to be a rewritten callee, and this fixture's
  initialiser is the cast. That refusal is the base behaviour.
- `sort_null_local` also carries `call to uncontracted function \`int\``.
  This is base behaviour (the without-default rows show it too) and is
  outside this card.

## 7. Files likely to conflict

`crates/qcore-c-gateway/src/lib.rs` (module list) and
`crates/qcore-c-gateway/src/indirect_calls.rs` (`TableFacts`, `Reader::value`).
The generated files `proof/QCore.lean`, `docs/agents/gateway.md`,
`docs/agents/README.md` and `docs/reports/INDEX.md` are resolved by
rerunning their generators. The librdkafka `contract-inventory.lock`,
`contracts.json` and `contracts.lock` are resolved by `providers/contracts.py
sync` and the pin.

## 8. Gates

| command | exit | counts / log |
| --- | --- | --- |
| `env.sh python3 providers/contracts.py sync` | 0 | `private/fq58/sync.log` |
| `env.sh quirin-audit pin --source-root <tree> --crate qcore-provider-librdkafka --function rd_kafka_topic_partition_list_sort` at 046accf6, 1a9b0d532, 26af7778, 66910c10 | 0 each | 258 pinned; `private/fq58/pin-*.log` |
| `env.sh python3 providers/contracts.py check` | 0 | `private/fq58/contracts-check.log` |
| `gate_slot.py lean -- gate_lean.py --module QCore.CompatibleFunctionCast --module QCore.Vectors.CompatibleFunctionCastVectors --audit AuditCompatibleFunctionCast.lean` | 0 | 1 audit passed; `private/fq58/lean-module.log` |
| `gate_slot.py short -- cargo test -p qcore-c-gateway --lib -- compatible_function_cast indirect_calls` | 0 | 8 passed; `private/fq58/unit.log` |
| `gate_slot.py short -- gateway_verdicts.py sync --suite cg22_callback_open_actuals --rule 11p` | 0 | 6 tests, 29 cases; `private/fq58/lock-sync.log` |
| `gateway_verdicts.py check --base 3c96189ec` | 0 | 32 locks, 327 suites; `private/fq58/verdicts-check.log` |
| `gate_slot.py short -- cargo test -p qcore-c-gateway` with 14 targeted suites | 0 | 151 passed; `private/fq58/targeted-gw.log` |
| `llp64_fixture_scan.py --stdin` (and `--strict`) over the new test files | 0 | 0 counted |
| `gate_slot.py build -- cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | `private/fq58/clippy-windows.log` |
| `gate_slot.py short -- cargo test -p qcore-frontend --test premise_formula_librdkafka -p qcore-contract --test production_symbolic_adoption --test contract_views --test bounds_contract --test descriptor_cells --test event_loop_clauses` | 0 | 44 passed; `private/fq58/targeted-contract.log` |
| `env.sh python3 scripts/gate_scope.py --base 3c96189ec --out private/gate` at `b2db19a6c` (scoped, not `--full`) | stopped (143) | see below; `private/fq58/gate-scope.log`, `private/gate/` |

The scoped gate ran its preflight and build-and-checks phases, and each step
passed:

- `submodules`: passed;
- `fmt` and `clippy`: 0;
- `lean`: 0, with all 674 audits passing (`check_lean_audits.py`, because a
  proof root changed);
- `python`: 933 tests, OK, with `gateway_verdicts check` reporting 33 locks
  and 328 suites;
- `provider-fmt`, `provider-clippy` and `provider-package-build`: 0;
- `provider-package-verify-all`: 5 packages verified;
- `provider-package-verify`: passed.

The `rust-suite` step waited one hour in the shared audit queue without
starting. At 08:32 UTC it was third, behind a draining rust-suite held by two
audits that had run for about 1.5 h. As the brief directs, I stopped the gate
(gate_scope pid 2709964 and its queued gate_slot pid 2745488). So
`rust-suite`, `provider-test` and the two `reevaluation` probes did not run
on this card, and the supervisor runs the Rust suite on the merged tip. The
gateway and contract suites this change touches passed in the targeted runs
above.
