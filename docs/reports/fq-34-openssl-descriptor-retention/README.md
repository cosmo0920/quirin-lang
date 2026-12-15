# FQ-34: OPENSSL-DESCRIPTOR-RETENTION

Card **FQ-34** (`OPENSSL-DESCRIPTOR-RETENTION`), base `7990ad584`, branch
`card/fq-34-openssl-descriptor-retention`. Triaged by FT-4
([row 62](../ft-4-followup-triage/README.md)); source
[OPENSSL-PROVIDER-REMAINING-CALLEES §2](../archive/contracts-and-premises/openssl-provider-remaining-callees/README.md).

## Check before building

`git log --oneline 7990ad584 --grep OPENSSL-DESCRIPTOR-RETENTION` is empty,
and the follow-up is open in `docs/reviews/r0_3/acceptance_matrix.json` with
the triage's text. At the base, `contract_retained_by.rs` admits only a
depth-one pointer as the retained position (`DEPTH_ONE`), and no declaration
of `SSL_set_fd` exists in any provider. The follow-up was open as triaged.

## Increment paragraph

See `increment_paragraph` in [integration-amendments.json](integration-amendments.json).

## What changed, file by file

**Vocabulary (contract specification C04.14, grammar G05).**

- `crates/qcore-schemas/src/retained_by.rs`: `Retention::descriptor`
  (`bool`, serde default `false` and omitted when `false`, so every existing
  retaining contract serializes byte for byte as before).
- `crates/qcore-contract/src/contract_loader.rs`: before the kind placement
  check, the `descriptor` kind of a retained `i32` whose mode is
  `resource_borrowed` moves into the retention (the MK-EVENT-DESCRIPTOR-QUANT
  precedent of a kind that belongs to a clause, not a position). The custody
  contract keeps a plain borrowed `i32`. A `descriptor` kind on any other
  borrowed position still rejects in `check_kinds`.
- `crates/qcore-contract/src/contract_retained_by.rs`: `declaration` takes
  the retained descriptors; such a retention bypasses the depth-one pointer
  check, sets `descriptor`, and refuses a guard. The holder is checked as
  before (a pointer, `global` or `result`).
- Literal `Retention { .. }` sites gained `descriptor: false`:
  `crates/qcore-c-gateway/src/contract_clause_standing.rs`,
  `crates/qcore-c-gateway/src/typed_access_path.rs` (test), and three
  `qcore-contract` tests.

**Gateway (rule 12t, amended in place).**

- `crates/qcore-c-gateway/src/retention_descriptor.rs` (new): the pure
  reading. `descriptor_name` reads a plain identifier only (never the literal
  placeholder or a predefined identifier); `DescriptorActual` classes an
  actual as the caller's descriptor, a tracked one, an untracked name, a
  constant or other; `retained()` maps only the first two to a decided class
  and never to `Static` or `Nothing`; `decide_class` is rule 12t's table over
  the classes.
- `crates/qcore-c-gateway/src/legacy_retained_by.rs`: for a descriptor
  retention the null-constant arm is skipped and `descriptor_spelling`
  replaces the pointer readers (literal, `&L`, `&X->f`, `&G`). Everything
  after it (the class lookup, the table, the records) is unchanged.
- `crates/qcore-c-gateway/src/legacy_classify.rs`: the W43 descriptor guard
  refuses a tracked descriptor passed to a callee outside the declared set.
  A retaining call carries its minted name (`qcore_retained__…`), which is
  never in that set, so every retaining call was refused. The guard now
  reads the callee's own name **only** where its declaration retains a
  descriptor. Every other retaining call keeps its minted name and its
  refusal (follow-up `RETAINING-CALL-DESCRIPTOR-BORROW`).
- `crates/qcore-c-gateway/src/lib.rs`: the module declaration.

The changes under `crates/*/src` are semantic. They admit a new clause shape
and decide its calls. No existing declaration has the shape, so no existing
call is read differently.

**Lean parity.**

- `proof/QCore/RetentionDescriptor.lean`, `proof/AuditRetentionDescriptor.lean`
  (new); `proof/QCore/Vectors/RetentionDescriptorVectors.lean` and
  `proof/QCore.lean` (generated).
- `crates/qcore-c-gateway/tests/vectors/retention_descriptor.vectors.json`
  (new, 25 rows): the single-source vectors bound to Rust by
  `tests/unit/retention_descriptor.rs` `decision_vectors_hold`.
- `proof/QCore/OpensslCalleeShapes.lean`, `proof/AuditOpensslCalleeShapes.lean`:
  the checker model gains `Premise.descriptorKind` / `Clause.descriptorKind`
  and `descriptor_retention_keeps_the_descriptor_borrowed` (the retained
  descriptor is borrowed, retained, kinded and never released in every
  accepted declaration), audited.

**OpenSSL user crate (`providers/quirin-provider-openssl`).**

- `contracts/openssl/ssl_io.qv`: `SSL_set_fd(s, fd)`, after
  `SSL_set_accept_state`, flexible, `documented "1.0.2"` (no HISTORY entry
  on the 1.0.2, 1.1.1 or 3.5 page). `s` and `fd` are borrowed; `fd` carries
  `descriptor` and is retained by `s`. The page says "a socket BIO is
  automatically created to interface between the ssl and fd"; the 3.5.5
  source makes it with `BIO_set_fd(bio, fd, BIO_NOCLOSE)`
  (`ssl_lib.c:1710-1731`), so the SSL uses the descriptor and never closes
  it. Installing the BIO frees the SSL's previous read and write BIO chains
  (`SSL_set_bio`, `SSL_set0_rbio`/`wbio`, the record layer's `tls_set1_bio`,
  and QUIC's `quic_set0_net_rbio`/`wbio`). The declaration therefore states
  what `BIO_free` states: the BIO callback slots and `meth_destroy` on `s`,
  `openssl_bio_free_callbacks`, `openssl_ex_data_callbacks` and
  `openssl_builtin_bio_methods`. It also states `meth_ctrl`: removing the
  output buffering BIO (`BIO_pop`) forwards `BIO_CTRL_POP` through the
  buffer BIO's ctrl to the old write BIO (`bf_buff.c`).
- `src/documented.rs`: `Premise::DescriptorKind(position)`, the premise set
  `SSL_FD_SET`, the `DOCUMENTED` entry (`Retains { item: 1, holder: 0 }`)
  and an `EX_DATA_AUDIT` entry (class `BIO`).
- `src/check.rs`: the expected clause for `DescriptorKind`; two pinned
  counts in the crate's own tests move with the declaration (premise
  clauses 108 → 111; ex_data `Runs` 31 → 32). `crates/qcore-frontend/tests/premise_formula.rs`
  counts the shipped premise statements against their Lean definitions; it
  moves likewise (ex_data 31 → 32, built-in BIO methods 10 → 11, BIO free
  2 → 3, total 108 → 111).
- `pinned/openssl-3.5.5.json`: regenerated by `scripts/pin_prototypes.py`
  with Clang 21 over the same headers (header digests unchanged); the only
  diff is the `SSL_set_fd` prototype.
- `quirin-plugin.json`, `quirin-provider-settings.json` (`contracts.py
  sync`), `contracts.lock` (`quirin-audit pin --load-path
  providers/user-crates-load-path.json --source-root
  private/fb-1a9b0d532/fluent-bit-clang-source --crate quirin-provider-openssl
  --function SSL_set_fd`: one insertion, 166 flexible).

`SSL_set_rfd` and `SSL_set_wfd` are not declared. The same reading covers
their retention, but their bodies differ: they reuse the other side's BIO
when the descriptor matches (`BIO_up_ref`), and their pages start at 1.1.1.
No analysed unit calls them (census: `SSL_set_fd` only), so they were not
needed.

**Fixtures and records.**

- `crates/qcore-c-gateway/tests/fixtures/contracts/retained_descriptor.qv`
  (new): synthetic `d_*` callees.
- `crates/qcore-c-gateway/tests/retention_descriptor.rs` (new) and
  `tests/locks/retention_descriptor.verdicts.lock` (new, 21 cases, citing
  rule 12t).
- `crates/qcore-c-gateway/tests/adversarial_never_safe.rs` (profile
  `clang_gap_retained_descriptor`) and `fixtures/adversarial_never_safe.json`
  (two cases: `retained-descriptor-constant-zero`,
  `retained-descriptor-closed-while-held`, both citing `12t` and
  `QCore.RetentionDescriptor`).
- `crates/qcore-contract/tests/retained_by_clause.rs`: one accepting and
  seven rejecting loader cases.
- `docs/QCORE_CONTRACT_SPEC_r0_3.md`: C04.6's kind table (borrowed row),
  C04.14's placement line, a new "Retained descriptors" subsection, and the
  provenance line. `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`: the G05
  retention bullet. `docs/agents/rules/12t.md`: the amendment;
  `docs/agents/gateway.md` (generated).

## Theorems added (`QCore.RetentionDescriptor`, 11, plus the vectors; one in `QCore.OpensslCalleeShapes`)

None uses `sorry` or `admit`, and none relies on a project axiom. Each
depends on at most `[propext, Quot.sound]`.

- `a_descriptor_is_never_static`: no descriptor actual maps to static
  storage.
- `only_a_name_is_decided`: a decision other than `undecided` comes only
  from the caller's descriptor or a tracked one.
- `a_descriptor_constant_is_undecided_in_every_holder`: a constant (`0`
  included) refuses in every holder.
- `the_global_holder_never_holds_a_descriptor`,
  `a_foreign_holder_never_holds_a_descriptor`.
- `a_descriptor_outlives_only_a_frame_holder_of_the_caller`: `outlives`
  only for the caller's descriptor in a frame holder.
- `a_descriptor_is_decided_by_the_pointer_table`: every descriptor actual is
  decided by `QCore.RetentionPath.decide` unchanged, so every
  `QCore.RetentionPath` theorem about records applies.
- `closing_a_held_descriptor_is_refused`,
  `closing_after_the_holder_ends_is_safe`,
  `a_tracked_holder_still_holding_a_descriptor_is_refused`,
  `releasing_the_holder_first_is_safe`: the controls as replays.
- `QCore.Vectors.RetentionDescriptorVectors.decision_vectors_hold`
  (generated): the 25 shared rows.

## Rust binding and controls

- `retention_descriptor::tests` (4): the vectors, the constant reading, the
  name reading (literal placeholder, `__func__`, member, arithmetic, cast,
  `&`, call are not names), and `global`.
- `tests/retention_descriptor.rs` through Clang (19 synthetic rows, 2
  OpenSSL rows), all pinned in the verdict lock:
  - Safe (5): the caller's descriptor in a frame holder (reset or not); a
    tracked descriptor whose frame holder is reset, or whose heap holder is
    freed, before `close`; the caller's descriptor in a heap holder freed in
    the body.
  - Unknown, `retention-released-while-held` (2): a tracked descriptor closed
    while a frame or heap holder keeps it.
  - Unknown, `retention-undecided` (9): the holder escapes by return; `0`;
    `-1`; `fd + 1`; a sentinel not yet tested; a caller-supplied holder;
    `global` with a formal; `global` with `0`; a rebound formal.
  - Unknown, other refusal (2): a member actual (access gate); closing the
    caller's own descriptor while a frame holder keeps it (`UnknownAlias fd`,
    the close of an untracked formal).
  - Control (1): `d_keep(&s, 0)`, a pointer retention of a null pointer
    constant, is still Safe. The pointer reading of `0` is unchanged.
  - The shipped `SSL_set_fd` loads as a descriptor retention by `s`. A
    caller handing its SSL the caller's descriptor (`set_fd`), and a Monkey
    `context_new`-shaped constructor returning the SSL, are Unknown
    (`callback-member-open`, from the BIO slot invocations without a run's
    member facts).
- Before the classifier change, the tracked-descriptor rows were
  refused by the W43 guard (`tracked descriptor fd passed to d_keep_fd,
  whose effect on it no declaration states`), observed in the first run.
  The guard reading is what lets rule 12t decide them.
- LLP64 scan over the changed and new test files: 0 counted, 0 found.

## Measured verdict movement

No existing declaration carries a descriptor retention, and the classifier
change applies only to such declarations. Every existing retaining
declaration serializes unchanged (`descriptor` is omitted when `false`).
So no pinned route, lock or probe can move, by construction. The targeted
suites, the verdict lock check and the scoped gate confirm it (gate table
below).

`SSL_set_fd` is in the OpenSSL **user** crate, which the shipped load path
does not read. On the opt-in route, Monkey's `context_new`
(`tls_openssl.c`) passes its formal `fd` and stores the SSL into a list
node it returns. The call now resolves to `SSL_set_fd`'s declaration
instead of `call to uncontracted function`. The row stays Unknown: the SSL
holder outlives the frame (`retention-undecided`), and without the run's
member facts the BIO slot invocations refuse first. Its other refusals (R1
to R3, R7, R8 of CURRENT-CONTEXT-NEW-TRIAGE) also stand. The opt-in route
was not run on this card. The prediction is that `context_new` stays
Unknown with `SSL_set_fd`'s leaf changed.

## What stays open

- `OPENSSL-DESCRIPTOR-RETENTION` is discharged and retired in
  [integration-amendments.json](integration-amendments.json).
- `RETAINING-CALL-DESCRIPTOR-BORROW` (new): the W43 descriptor guard reads a
  retaining call's minted name, so a tracked descriptor passed to a
  **borrowed** `i32` of any retaining declaration without a descriptor
  retention is refused as undeclared. This card does not widen that, because
  it would move rows outside its follow-up.

## Findings

1. The W43 guard never admitted a tracked descriptor at a retaining call:
   minted names are never in `declared_callees`. This is recorded as
   `RETAINING-CALL-DESCRIPTOR-BORROW`, fail-closed today.
2. Without a run's member facts, a call that frees the SSL's BIO chains
   refuses at the slot invocations (`callback-member-open`) before rule 12t
   reads the retention. On the shipped OpenSSL route the run supplies those
   facts.

## Files likely to conflict

The sibling OpenSSL cards (FQ-31, FQ-32, FQ-33) are likely to touch:
`providers/quirin-provider-openssl/src/documented.rs` (entries, premise
constants, `EX_DATA_AUDIT`), `src/check.rs` (the two pinned counts),
`pinned/openssl-3.5.5.json`, `quirin-plugin.json`,
`quirin-provider-settings.json`, `contracts.lock` and
`contracts/openssl/ssl_io.qv`. Regenerate the generated files and sum the
counts. Also likely: `docs/agents/rules/12t.md`, `docs/agents/gateway.md`
(generated), `docs/QCORE_CONTRACT_SPEC_r0_3.md` C04.14,
`crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`,
`crates/qcore-c-gateway/tests/adversarial_never_safe.rs`, `proof/QCore.lean`
(generated), `docs/reports/INDEX.md` (generated).

## Gate

Scoped gate at `dcf45dcb5`: `sh private/toolchain/env.sh python3
scripts/gate_scope.py --base 7990ad584 --out private/gate`, **exit 0, 14
steps passed** (log `private/gate/gate.json`, `private/fq34/gate.log`).

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 checked |
| fmt, provider-fmt | 0 | |
| clippy, provider-clippy (`-D warnings`) | 0 | |
| lean (`check_lean_audits.py`) | 0 | 661 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 933 tests |
| provider-package-build, verify-all, verify | 0 | 5 packages |
| rust-suite (`run_test_binaries.py`) | 0 | 771 units, 11,192 passed, 0 failed, 25 ignored |
| provider-test (providers workspace) | 0 | 224 passed, 0 failed, 1 ignored |
| reevaluation_probe, reevaluation_followup | 0 | |

Targeted checks before the gate (all exit 0 unless noted):

| Command | Result |
|---|---|
| `gate_lean.py --module QCore.RetentionDescriptor --module QCore.Vectors.RetentionDescriptorVectors --audit AuditRetentionDescriptor.lean` | 0 (first run 1: two unused simp arguments, fixed) |
| `gate_lean.py --module QCore.OpensslCalleeShapes --audit AuditOpensslCalleeShapes.lean` | 0 |
| `cargo test -p qcore-c-gateway --lib` and 23 retention, descriptor, OpenSSL and adversarial targets | 0 |
| `cargo test -p qcore-contract -p qcore-schemas` | 0 |
| `cargo test -p qcore-frontend --test premise_formula -p qcore-audit --test contract_dependencies_report` | 0 after the count re-pin (first run 101: 31 → 32) |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-openssl` | 0, 27 + 2 passed (first run: two count pins, re-pinned) |
| `gateway_verdicts.py sync --suite retention_descriptor --rule 12t`, `gateway_verdicts.py check` | 0, 21 cases; 16 locks OK |
| `providers/contracts.py sync`, `sync-users`, `check`, `check-users`; `package.py checkers` | 0 |
| `quirin-audit pin … --crate quirin-provider-openssl --function SSL_set_fd` | 0, 166 flexible |
| `gen_decision_vectors.py --check`, `gen_rule_docs.py --check`, `build_docs_index.py --check`, `check_report_hygiene.py`, `apply_amendments.py --check` | 0 |
| `cargo clippy --target x86_64-pc-windows-msvc -p qcore-schemas -p qcore-contract -p qcore-c-gateway --all-targets -- -D warnings`; provider crate clippy | 0 |
| LLP64 fixture scan over changed test files | 0 counted |

## Integration fix (FQ8)

`tests/retention_descriptor.rs` hashes the OpenSSL modules it loads
(`ssl.qv`, `ssl_ctx.qv`, `ssl_io.qv`, `ssl_handshake.qv`, …). FQ-31, FQ-32
and FQ-33 edit those modules, so the merged `contracts_sha256` of the two
OpenSSL cases (`openssl::context_new`, `openssl::set_fd`) moved from
`6c171a2b…` to `d5f29dd5…`. No verdict or diagnostic moved. The lock was
re-synced with `gateway_verdicts.py sync --suite retention_descriptor`
(21 cases, 8 tests passed), and only those two digests changed.
