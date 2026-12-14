# FQ-05: RETURN-CALL-ACTUAL-NULL-UNTRACKED-ROOT

Card for matrix follow-up `RETURN-CALL-ACTUAL-NULL-UNTRACKED-ROOT` (registered
by RETURN-STRICT-MEMBER-NULL-UNTRACKED-ROOT; triaged by FT-4, Batch B, row 19,
effort M, area gateway). USER DIRECTION 2026-12-13: one card per remaining
named follow-up. Base `56f0bf31b`. Gateway rule **74va**, Lean module
`QCore.BorrowedActualNullRoot`.

## Increment

**FQ-05 (gateway rule 74va).** C02-P's borrowed actual
(`borrowed_actual::borrowed_actual_spans`, and `variadic_nested::tail_access_spans`
for declared variadic data tails) exempted a `ROOT -> FIELD` actual over a
never-bound root at a `Borrowed` position from the lexical indirect-access gate
and attached no base obligation for `ROOT`. Premise 4 (never bound) says
nothing about nullness, so `k_read(p->n, 0, 0); return 0;` and
`return k_read(p->n, 0, 0);` through `const struct s *p = 0;` were `Safe`, the
same admitting gap rule 74v closed for B01's return read. Each admitted span is
now classified by `borrowed_actual_base`: `ROOT - > FIELD ...` records `ROOT`
on the new `ContractCall::borrowed_actual_bases`, and `transfer` checks family
S's base obligation (`null_premise_route::base_resolves`, or
`is_const_cursor`) before the call's effects, refusing with
`unknown_alias:ROOT` without suppressing the call's custody diagnostics. A `.`
record-value read records nothing; any other spelling is not exempted
(fail-closed, unreachable from today's whitelist). The direction is refusing
only: Safe to Unknown on possibly-null roots, no other verdict moves (two
unintended derived-return moves the first gate found are fixed, §5).

## 1. Re-verification

The entry was still open at `56f0bf31b` and said what the triage says. Its
source report (`docs/reports/archive/gateway-and-clang/return-strict-member-null/README.md`
§2 and §7) measured both spellings `Safe` at `497c859fc` and `8434d92a3`.
Nothing on `main` between the triage base and `56f0bf31b` touched
`borrowed_actual.rs` or the `ContractCall` transfer, so the gap was live. No
`depends_on`.

## 2. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/borrowed_actual.rs` | `BorrowedActualBase` (`Value` / `Root(name)` / `Declined`) and `borrowed_actual_base`, the rule 74va reader; unit test `rule_74va_read_vectors_hold` binds it to the Lean `readVectors`. |
| `crates/qcore-c-gateway/src/legacy_classify.rs` | Both C02-P sources (`borrowed_actual_spans`, `tail_access_spans`) pass through `push_c02p_actuals`: `Root` keeps the exemption and records the root (deduplicated), `Value` keeps the exemption, `Declined` drops it (the lexical gate governs). The roots go on the `ContractCall`. |
| `crates/qcore-c-gateway/src/legacy_c.rs` | `LegacyInstruction::ContractCall::borrowed_actual_bases: Vec<String>` (serde default, skipped when empty, so existing serialised IR is unchanged). |
| `crates/qcore-c-gateway/src/legacy_transfer.rs` | `transfer_base`: for each recorded base, family S's obligation (`base_resolves` or `is_const_cursor`); failure inserts `UnknownAlias { variable }` and the call's effects still apply. On the derived-return CFG (non-empty `exact_return_bases`, rule 119) the bases are read through `derived_member_return::read_view`, the view family S uses there (§5). |
| `legacy_joined_provenance.rs`, `legacy_member_handoff.rs`, `legacy_owned_out_member.rs`, `tests/contract_dependencies.rs`, `tests/unit/audit_ir_fragments.rs`, `tests/unit/legacy_c.rs` | The new field threaded through constructors and patterns (empty). |
| `crates/qcore-c-gateway/tests/borrowed_actual_null_untracked_root.rs` | End-to-end controls and the 24-case verdict lock (below). |
| `crates/qcore-c-gateway/tests/locks/borrowed_actual_null_untracked_root.verdicts.lock` | New lock (24 cases). |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Rule 74va enrolled with two must-never-be-Safe cases (statement and return position). |
| `proof/QCore/BorrowedActualNullRoot.lean`, `proof/AuditBorrowedActualNullRoot.lean`, `proof/QCore.lean` | Lean parity module and its audit (generated import). |
| `docs/agents/rules/74va.md`, `docs/agents/README.md`, `docs/agents/gateway.md` | Rule text and its generated index/topic entries. |

Every change under `crates/*/src` is a behaviour change of rule 74va (refusing
only); none is an extraction.

## 3. Theorems (`QCore.BorrowedActualNullRoot`, 12, all audited)

| Theorem | Statement |
|---|---|
| `the_fix_only_refuses_more` | whatever the tip admits, the base admitted |
| `outside_c02p_unchanged` | an actual C02-P did not exempt keeps the base verdict |
| `a_value_read_is_unchanged` | a `.` record-value read keeps the base verdict |
| `a_root_read_needs_its_base` | a `Root r` read is admitted exactly when family S's obligation `ok r` holds |
| `a_declined_read_defers` | a declined spelling gets the lexical gate's verdict |
| `a_single_arrow_actual_gets_family_s_verdict` | `r -> f` gets family S's verdict on `r` |
| `a_chained_arrow_actual_gets_family_s_verdict` | `r -> f -> ...` gets family S's verdict on `r` |
| `a_discharged_root_keeps_its_admission` | a root whose obligation discharges stays admitted |
| `the_root_is_the_dereferenced_name` | `Root r` only for a span starting `r - > ident` |
| `a_value_read_starts_with_dot` | `Value` only for a span starting `ident . ident` |
| `old_misses_the_base` | `k_read(p->n, ...)` with a failing obligation: base admits, tip refuses |
| `read_vectors_hold` | the 13 `readVectors` rows agree with `borrowedActualBase` |

Binding: `readVectors` (13 rows) is parsed by the Rust unit test
`borrowed_actual::tests::rule_74va_read_vectors_hold`, which runs
`borrowed_actual_base` on each spelling. Premises stated, not proved: the token
classes and the flow check's `ok` (trust boundary 28).

## 4. End-to-end controls

`crates/qcore-c-gateway/tests/borrowed_actual_null_untracked_root.rs`, on the
generic `k_*` surface of `fixtures/contracts/descriptor_generic.qv`
(`__PTRDIFF_TYPE__ k_read(int, void *, __SIZE_TYPE__)`, all `Borrowed`):

* **Positive (refused, `Unknown`, `unknown_alias:p`), 11 rows:** both follow-up
  spellings (statement `k_read(p->n, 0, 0); return 0;` and return
  `return k_read(p->n, 0, 0);`), B01 call-in-scalar `return 1 + k_read(...)`,
  a mutable root, a `(void *)0` null, a pointer member `p->buf`, a chain
  `p->q->n`, a rule-83 null-joined root, condition and assignment positions,
  and a null second actual beside a formal first actual.
* **Negative (`Safe`), 12 rows:** unbound formal (return, statement),
  uninitialised local, copy of a formal, null-guarded local (return, statement),
  record-value `v.n` (return, statement), pointer member of a formal, chain of a
  formal: all with no premise; a root loaded from a formal's member
  (`p = f->next`) in return and statement position keeps `Safe` only under rule
  14n's named premise on `p`.
* **Custody not suppressed:** a null root beside a leaked `k_alloc` result is
  `Unsafe` with `leak` and `unknown_alias:p`.
* **Derived-return CFG:** `derived_return_cfg_reads_bases_through_family_s_view`
  checks that `return in_name(ic->in);` in a summarised helper keeps `Safe`
  and that `return in_name(p->in);` through a null local `p` on the same CFG
  is not `Safe`.
* **Lock:** the 24 cases above are pinned in
  `tests/locks/borrowed_actual_null_untracked_root.verdicts.lock`.

## 5. Verdict movement

The intended movement is Safe to Unknown on a possibly-null never-bound root
read by a C02-P borrowed actual. Both follow-up spellings were `Safe` at the
source card's base and tip and are `Unknown` here; the new lock pins them.

The first scoped gate on `4ce516f51` (`private/gate-2`) measured two moves the
fix did not intend, both Safe to Unknown with
`unmodeled call, aggregate or indirect access in return expression`:

| Pin | Base | At `4ce516f51` | At the tip |
|---|---|---|---|
| `derived_result_returned::rule_119_derived_member_array_decay_and_address_returns_certify` (`source_name`) | Safe | Unknown | Safe |
| `slot_move_interior_borrow` lock, `chunk_lifecycle_source_name_tip` | Safe | Unknown | Safe |

Cause: on the derived-return CFG (`build_derived_return_cfg`, rule 119) the
summarised formal `ic` is seeded with a possibly-null binding to its derived
base site. Family S reads such a base through
`derived_member_return::read_view`, which presents a clean name-only derived
base as untracked and non-null (as an unseeded formal is on the ordinary
CFG). Rule 74va read the raw state, so `return in_name(ic->in);` raised
`unknown_alias:ic` inside the derived probe, and the route fell back to the
unmodeled-return refusal. A bisection with the check disabled, and with the
recording disabled, restored `Safe` both times. Commit `b9310b97c` reads the
bases through the same view under the same guard (non-empty
`exact_return_bases`), so 74va's obligation is family S's on that CFG as well.
Both pins are back to their base values, unchanged, and nothing was re-pinned.
A null local root on that CFG still refuses (§4).

No other existing lock, pinned expectation or corpus row moved in the scoped
gate (11,074 tests passed; only these two failed).

## 6. What stays open

`RECORD-VALUE-NULL-MEMBER-DEREF` (registered). A `.` read through a record
value whose pointer member is null is outside this card's root obligation.
Family S has the same gap. Measured with a temporary, uncommitted probe test at
`b9310b97c`, with `descriptor_generic`'s `k_read`:

| Body of `w` | Verdict |
|---|---|
| `struct s r = {0}; return k_read(r.q->n, 0, 0);` | Safe |
| `struct s r = {0}; k_read(r.q->n, 0, 0); return 0;` | Safe |
| `struct s r = {0}; return r.q->n + 1;` (family S) | Safe |

Rule 74va classifies `s . ptr - > n` as `Value`, which keeps the base
behaviour. It is not made worse, but it is not fixed either. A chain
`p->q->n` checks only `p`, as family S does.

## 7. Gate

The scoped gate ran on the tip `92e6e776f`. It plans `full` mode because the
diff reaches `qcore-c-gateway`; it was not run with `--full` or `--landing`.
Logs are under `private/gate-3/`, which is untracked.

| Command | Exit | Counts |
|---|---|---|
| `env.sh python3 scripts/gate_scope.py --base 56f0bf31b --out private/gate-3`: submodules | 0 | 1 submodule |
| fmt / clippy (`-D warnings`) | 0 / 0 | |
| lean (`check_lean_audits.py`) | 0 | 653 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 922 tests, 0 skipped |
| rust-suite (`run_test_binaries.py`) | 0 | 761 units, 11,077 passed, 0 failed, 25 ignored |
| probes `reevaluation_probe`, `reevaluation_followup` | 0 / 0 | |
| `env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 653 audits (`private/lean-audits.log`) |
| Windows Clippy: `cargo clippy -p qcore-c-gateway --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings` | 0 | `private/win-clippy-2.log` |
| LLP64 scan over the changed test files | 0 | 0 counted |
| `apply_amendments.py … --check`, `check_report_hygiene.py`, `gen_rule_docs.py` | 0 / 0 / 0 | |

An earlier gate on `4ce516f51` (`private/gate-2/`) exited 1. The rust suite
had 2 failures, attributed and fixed in §5. All its other steps passed.

## 8. Findings

* The derived-return interaction (§5). It was found by the scoped gate and
  fixed in `b9310b97c`. It shows that any new flow obligation on a base must
  read the base through the derived-return view family S uses, or it moves rule
  119's summaries.
* The record-value member gap (§6), registered as a follow-up.
* The earlier headless session's first gate (`private/gate`, at `4062e6d59`)
  failed 5 Python tests: 74va was not enrolled and the new test file had no
  lock. Its second commit `3e18d8ae3` fixed both, and the Python step passes
  at `4ce516f51` (922 tests).

## 9. Files likely to conflict

`crates/qcore-c-gateway/src/legacy_c.rs` (`ContractCall` field list),
`legacy_classify.rs`, `legacy_transfer.rs`,
`tests/fixtures/adversarial_never_safe.json`,
`tests/support/rule_entry_points.rs`, `docs/agents/README.md`, and the generated
`proof/QCore.lean`, `docs/agents/gateway.md`, `docs/reports/INDEX.md`.
