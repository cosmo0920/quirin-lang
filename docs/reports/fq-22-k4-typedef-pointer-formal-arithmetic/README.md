# FQ-22: K4-TYPEDEF-POINTER-FORMAL-ARITHMETIC

Card for matrix follow-up `K4-TYPEDEF-POINTER-FORMAL-ARITHMETIC` (registered by
K4-FORMAL-CUSTODY-ALIASES; triaged by FT-4, Batch F, row 52, effort S, area
gateway). USER DIRECTION 2026-12-13: one card per remaining named follow-up.
Base `1e576b48c`. Gateway rule **68a**, Lean module `QCore.PointerTypedefFormal`.

## Increment

**FQ-22 (gateway rule 68a).** The lexical declaration reader
(`typed_field_access.rs`) gives each name one scalar-element answer
(W43-INDIRECT-ACCESS-GENERAL's `ScalarElement`). For a formal it read that
answer from the specifier list and the declarator alone. The shared classifier
answers a pointer typedef (`typedef char *cfl_sds_t;`) as unresolved, so
`cfl_sds_t description` had no element, while `char *description` has one.
Every consumer of that answer therefore decided the two spellings differently,
and `metric_escape` (`cmt_encode_prometheus.c:80`) kept an `unknown_alias`
report that its spelled twin does not. The consumers are W43's index
traversal, the subscript and arithmetic readers, and the typed roots.

C11 6.7.8p3 makes a typedef name a synonym for its type. Rule 68a applies
where every typedef declaration of `A` in the unit is `typedef SPEC * A;`
(rule 68's table) and `SPEC` resolves to a scalar. There, a formal declared
exactly `A NAME` gets the element that `SPEC * NAME` gets. The declared type is
`Opaque` under both spellings already, so after this reading the two
declarations differ in no fact the reader records.

Measured on the K4 probe: the typedef'd `metric_escape` reduction moves from
`Unknown` to `Safe`, the same answer as its `char *` twin. No other probe row
moves.

## 1. Re-verification

`git log --oneline 1e576b48c --grep K4-TYPEDEF-POINTER-FORMAL-ARITHMETIC` is
empty. The entry was open in `docs/reviews/r0_3/acceptance_matrix.json` and said
what the triage says. The K4 probe
(`docs/reports/archive/wave-48/k4-formal-custody-aliases/scripts/probe.rs`) was
copied unchanged to a scratch integration test. It was run at `1e576b48c` and
reproduced the source report's answers exactly
([artifacts/probe-base-1e576b48c.txt](artifacts/probe-base-1e576b48c.txt)).
The typedef'd `metric_escape` and B2 are `Unknown` (`unknown_alias`). B1, B3,
B4, B5, B6 and the spelled forms are `Safe`. No `depends_on`.

Sibling cards (not merged, read only):
- FQ-12's rule 61a and FQ-21's rule 61b read struct aliases (`A * B` with
  `typedef struct TAG A`) at W44 positions. They do not touch the
  scalar-element reader or pointer typedefs.
- Rule 68 (`pointer_typedef_member.rs`) already desugars pointer typedefs, but
  only for record members. Rule 68a reuses its typedef table
  (`TypedAccessModel::pointer_typedefs`).

## 2. Locating the reader

The scratch experiment was an environment-gated branch in the free function
`scalar_element` (since removed). It gave a declaration with no `*` and no
array, spelled by a single-pointer typedef to a scalar, the answer
`ScalarElement::Pointer`. With the branch on, every typedef'd probe row
answered as its spelling: `metric_escape` and B2 became `Safe`. Nothing else
moved, and the two out-of-scope K4 rows (`rd_dl_close` with
`dynamic_library`, `mk_config_print_error_msg`) stayed `Unknown`. The reader
is therefore the scalar-element answer and not the transfer.

The declared-type answer (`declared_type_noting`) is already `Opaque` for both
spellings:
- `char *` has a scalar class at one star, which the reader refuses as
  `PointerToScalar`.
- `x_sds_t` is a disagreeing or unread typedef, refused as `Opaque`.

So the element answer is the only fact in which the two spellings differ.

## 3. What changed, file by file

| File | Change |
|---|---|
| `crates/qcore-c-gateway/src/pointer_typedef_formal.rs` | New: rule 68a's decision `formal_scalar_element(agreeing, plain_formal, scalar_pointee)`. Unit tests: the typedef'd and spelled formals read alike (including a `const char *` typedef and a typedef'd scalar pointee); qualified, `register`, starred and array formals, disagreeing aliases, `void`, struct, union, unresolved, double-pointer, `* const` and `volatile` typedefs, and a block-scope local read nothing new; `decision_vectors_hold` binds the decision to the shared rows. |
| `crates/qcore-c-gateway/src/typed_field_access.rs` | Hook only: the accessor `TypedAccessModel::pointer_typedef_formal_element`, and one `.or_else` in `read_parameters` asked only when the spelled reader gave no element. `read_locals`, the shared classifier, the declared-type reader and rule 68's member classes are unchanged. |
| `crates/qcore-c-gateway/src/lib.rs` | `mod pointer_typedef_formal;`. |
| `crates/qcore-c-gateway/tests/vectors/pointer_typedef_formal.vectors.json` | New `decision-vectors/1` table `formal_scalar_element` (8 rows, every Boolean combination). |
| `crates/qcore-c-gateway/tests/pointer_typedef_formal.rs`, `tests/locks/pointer_typedef_formal.verdicts.lock` | New locked suite (10 cases, below). |
| `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Rule 68a enrolled with two must-never-be-Safe cases. |
| `proof/QCore/PointerTypedefFormal.lean`, `proof/AuditPointerTypedefFormal.lean`, `proof/QCore/Vectors/PointerTypedefFormalVectors.lean` (generated), `proof/QCore.lean` (generated) | Lean parity and audit. |
| `docs/agents/rules/68a.md`, `docs/agents/README.md`, `docs/agents/gateway.md` (generated) | Rule text and its index entries. |

The only change under `crates/*/src` is the rule 68a behaviour change above,
which admits only what the spelled form admits. There is no extraction.

## 4. Theorems (`QCore.PointerTypedefFormal`, 8, all audited)

| Theorem | Statement |
|---|---|
| `an_agreeing_alias_formal_is_its_pointer_spelling` | `elementAlias (some spec) ⟨plain, 0 stars, 0 dims⟩ = element ⟨spec, 1, 0⟩`: the synonym reading is the spelled reader's answer |
| `a_disagreeing_alias_reads_nothing` | no agreeing single-pointer typedef: no element |
| `a_qualified_formal_reads_nothing` | a formal whose specifier list is not the alias alone: no element |
| `a_starred_or_array_formal_reads_nothing` | `A * NAME` or `A NAME[...]`: no element |
| `a_non_scalar_pointee_reads_nothing` | a record, `void` or unresolved pointee: no element |
| `an_admitted_reading_is_the_pointer_element` | the reading only ever yields `pointer` (never an array element) |
| `the_decision_fails_closed` | `admits a p s = true → a ∧ p ∧ s` |
| `the_decision_is_the_models` | `elementAlias fact f = some .pointer ↔ admits fact.isSome (plainShape f) (fact == some .scalar)`: the Rust's three premises are exactly the model's |

Two more audited theorems come from the generated vectors module:
`formal_scalar_element_vectors_hold` and `formal_scalar_element_vectors_count`.
They live in `QCore.Vectors.PointerTypedefFormalVectors`.

**Binding.** The 8 rows are read by the Rust unit test
`pointer_typedef_formal::tests::decision_vectors_hold`, which runs
`formal_scalar_element`. The same rows are checked in Lean against `admits`.

**Premises stated, not proved.** Faithful tokenisation of the unit's typedef
declarations and of the formal's declaration (trust boundary 28). The claim
that every consumer reads nothing else that differs between the spellings is
argued in §2: the declared type is `Opaque` in both. It is not modelled
consumer by consumer.

## 5. End-to-end controls (`tests/pointer_typedef_formal.rs`, locked)

Synthetic contracts mirror the probe's (`x_len` borrowed, `x_cat` with a
slot-moved buffer, `x_free` released). `size_t` is spelled `__SIZE_TYPE__`.

| Case | Body | Tip | With the hook disabled |
|---|---|---|---|
| `t01_escape_typedef_formal` | `metric_escape`, `x_sds_t description` | Safe | Unknown `unknown_alias:description` |
| `s01_escape_spelled_formal` | the same, `char *description` | Safe | Safe |
| `t02_reduced_typedef_formal` | B2: switch on `d[i]` in a loop, `x_cat(buf, d + i, 1)` | Safe | Unknown `unknown_alias:d` |
| `s02_reduced_spelled_formal` | B2, `char *d` | Safe | Safe |
| `t03_reduced_typedef_scalar_pointee` | B2 through `typedef x_u8 *x_bytes_t` (pointee is a scalar typedef) | Safe | Unknown `unknown_alias:d` |
| `s03_reduced_spelled_scalar_pointee` | the same, `x_u8 *d` | Safe | Safe |
| `t04_released_typedef_formal` | subscript, arithmetic actual, then `x_free(d)` | Unknown (`unknown_alias:d`, unmodeled formal address) | same |
| `s04_released_spelled_formal` | the same, `char *d` | Unknown (same keys) | same |
| `n01_qualified_typedef_formal` | B2 with `const x_sds_t d` | Unknown `unknown_alias:d` | same |
| `n02_typedef_local_copy_of_formal` | a block-scope `x_sds_t d = f;` | Unknown `unknown_alias:d`, `unknown_alias:f` | same |

"With the hook disabled" was measured by a temporary environment switch on the
hook (removed before commit):
[artifacts/suite-hook-disabled.txt](artifacts/suite-hook-disabled.txt) lists
the three rows that differ. Every typedef'd row now answers exactly as its
spelled twin. Lock synced with
`gateway_verdicts.py sync --suite pointer_typedef_formal --rule 68a` (10
cases).

**Adversarial corpus** (must never be `Safe`; both pass at tip):
- `pointer-typedef-formal-read-after-release`: `q_free(d);` and then
  `d[0]` / `q_observe(d + 1)`.
- `pointer-typedef-formal-interior-transfer`: `q_transfer(d + i)` inside a
  subscripting loop.

**Probe at tip** ([artifacts/probe-tip.txt](artifacts/probe-tip.txt)): the
typedef'd `metric_escape` and B2 are `Safe`. Every other row is unchanged,
including `rd_dl_close` with `dynamic_library` (W43-DESCRIPTOR-W4-SUMMARIES)
and `mk_config_print_error_msg` (K4-RELEASE-BEFORE-NO-RETURN-SUMMARY), which
both stay `Unknown`.

## 6. What stays open

- **Block-scope locals and record-pointee typedef formals**
  (`K4-TYPEDEF-POINTER-LOCAL-ELEMENT`, registered).
  - A local `cfl_sds_t s;` still gets no element. Locals are common in Fluent
    Bit (`flb_sds_t`), and their verdict movement was not measured here.
  - A formal `typedef struct T *T_p; void f(T_p p)` still has the declared type
    `Opaque` where `struct T *p` has `RecordPointer(T)`.
  - Both are the same synonym reading over more consumers. Each needs its own
    measurement on the corpus route.
- **Corpus measurement.** This card did not run the opt-in `current` route
  (scoped gate only). Predicted: `metric_escape` moves `Unknown -> Safe`. Any
  other row with a scalar pointer-typedef formal (`cfl_sds_t` / `flb_sds_t`
  formals) can move only to the answer its `char *` spelling already gets.
  The integrator's landing measurement owns the count.

## 7. Findings

- The B2 shape, once read, is `Safe` under both spellings. The t04/s04 shape
  (an arithmetic actual and then a release of the formal) is refused under
  both spellings with `call has an unmodeled formal address or borrowed
  expression`. This is an existing parity, not this rule's.
- The scalar-element reader is shared by formals and locals (`read_parameters`
  and `read_declaration`). The hook is placed only in `read_parameters`.

## 8. Files likely to conflict

- `crates/qcore-c-gateway/src/typed_field_access.rs` (hook block after rule
  68's accessor; one line in `read_parameters`).
- `crates/qcore-c-gateway/src/lib.rs` (module line after
  `pointer_typedef_member`).
- `tests/fixtures/adversarial_never_safe.json` and
  `tests/support/rule_entry_points.rs` (appended entries).
- Generated: `proof/QCore.lean`, `docs/agents/README.md`,
  `docs/agents/gateway.md`.

## 9. Gate

Scoped gate on `52c582c47` (`sh private/toolchain/env.sh python3
scripts/gate_scope.py --base 1e576b48c --out private/gate`, no `--full` or
`--landing`). Record: [gate/gate-52c582c47.json](gate/gate-52c582c47.json).

| Step | Exit | Counts / note |
|---|---:|---|
| submodules | 0 | 1 submodule, libevent `d82464a27` |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| Clippy (`cargo clippy --all-targets -- -D warnings`) | 0 | |
| Lean (`check_lean_audits.py`) | 0 | 658 audits |
| Python (`unittest discover -s scripts/tests`) | 1 | 929 tests. The one failure was `test_real_repository_passes_hygiene_and_index_checks`: `docs/reports/INDEX.md` was stale against this report directory, which was in the working tree but not yet committed. The index was regenerated and committed with the report. The rerun is below. |
| Rust suite (`run_test_binaries.py`) | 101 | 765 units, 11,136 passed, 4 failed, 25 ignored. All 4 failures are the reading-site digest pin: `libc_reading_site_evidence` (3) and `reading_site_domain` (1) failed with "artifact reference mismatch: typed_field_access.rs". The digest was re-pinned in `e56812ae6`, following the rule 61, 68, 74e, 79 and 81 precedent; `fn scalar_pointer_result` is unchanged. Both suites then pass (6 and 1). No other test, lock or pinned verdict moved. |
| reevaluation probes | 0 | `reevaluation_probe`, `reevaluation_followup` |

Targeted checks run before the gate, all exit 0:
- `gateway_verdicts.py check --base 1e576b48c` (14 locks).
- `cargo test -p qcore-c-gateway --test pointer_typedef_formal --test adversarial_never_safe`.
- `cargo test -p qcore-c-gateway --lib -- pointer_typedef typed_field_access` (46 passed).
- `gate_lean.py --module QCore.PointerTypedefFormal --audit AuditPointerTypedefFormal.lean`.
- `gen_decision_vectors.py --check`.
- `test_decision_vectors.py` (23) and `test_adversarial_enrollment.py` (8).
- The LLP64 fixture scan (0 counted).
- `apply_amendments.py --check` and `check_report_hygiene.py`.

Windows-target Clippy (`cargo clippy -p qcore-c-gateway --all-targets --target
x86_64-pc-windows-msvc --keep-going -- -D warnings`): exit 0.

**Python rerun.** The full Python suite was queued in the short lane, but a
rust-suite job held that lane for about two hours, so the queued rerun was
stopped. Instead, the one failing test file was rerun directly after the index
was regenerated: `python3 -m unittest scripts/tests/test_report_hygiene.py`
exited 0 (5 tests, OK). `check_report_hygiene.py` also exited 0. The integrator's
landing gate reruns the whole suite.
