# FQ-19: `a - -2000` is not a decrement

Base `b5b08dea4` · Branch `card/fq-19-tokenizer-negative-operand-decrement` ·
Follow-up `TOKENIZER-NEGATIVE-OPERAND-DECREMENT` (retired) · Gateway rule
[5a](../../agents/rules/5a.md) · Lean `QCore.TokenStepAdjacency`

## Increment paragraph

**FQ-19 (2026-12-14).** The lexical gateway's tokenizer emits one byte per
punctuator, so `x--` and `x - -2000` both read `-`, `-`, and
`classify_simple_base`'s step gate refused rd_kafka_offset2str's
`llabs(offset - -2000)` as an `unmodeled increment or decrement expression`.
`Token` now carries `separated_sign`, set only on a `+`/`-` the tokenizer
emitted right after the same sign with white space or a comment between them;
a line splice never separates (C11 5.1.1.2 phase 2 deletes it before phase 3
forms tokens), and every synthetic or rewritten token carries `false`, which
keeps its pair a step. The step gate and the scalar write reader behind the
multiple-writes refusal read steps through `Token::is_step_pair`, so the census
statement is refused for its real cause (the uncontracted callee) and
`v = a - -2000` writes `v` alone. Every other text-only step reader, rule 10a's
refused-write frame included, is unchanged. Lean: 11 audited theorems and two
decision-vector tables bound to the real tokenizer.

## Check before building

`git log --oneline b5b08dea4 --grep TOKENIZER-NEGATIVE-OPERAND-DECREMENT` is
empty, and at the base `has_increment` was still the text window
`["+", "+"] | ["-", "-"]` (`legacy_classify.rs`). The follow-up was open as the
triage (FT-4, row 74) stated.

## What changed

- `crates/qcore-c-gateway/src/legacy_tokens.rs`: `Token.separated_sign`
  (`#[serde(default, skip_serializing_if = "is_false")]`, so a stored token
  object without such a pair keeps its bytes); the tokenizer tracks a `gap`
  (white space, new-line, either comment form, a directive; not a splice) and
  flags a `+`/`-` emitted across a gap after the same spelling;
  `Token::is_step_pair`.
- `crates/qcore-c-gateway/src/legacy_classify.rs`: `has_increment` reads
  `tokens.windows(2).any(Token::is_step_pair)`; the four `scalar_effect` calls
  pass the statement's tokens.
- `crates/qcore-c-gateway/src/legacy_c.rs`: `may_write_names` is now a thin
  wrapper of `may_write_names_with(texts, step)`, with the same text-pair step
  predicate (no behaviour change); new `may_write_token_names(tokens)` uses
  `Token::is_step_pair`.
- `crates/qcore-c-gateway/src/legacy_condition_routes.rs`: `scalar_effect`
  takes tokens and reads writes with `may_write_token_names`. It was the
  second reader that took `x - -1` for a step: with only the gate fixed,
  `v = a - -2000` moved from `Safe` (rule 41 rescued the step refusal) to
  `Unknown` (`multiple scalar writes`), which is why both readers move together.
- 39 other files under `crates/qcore-c-gateway/src` and `tests/unit`: the 69
  synthetic `Token { .. }` literals gain `separated_sign: false`, mechanically
  (the compiler's E0063 sites), so every synthetic pair stays a step.
- `crates/qcore-c-gateway/tests/scalar_statement_forms.rs`: fixtures
  `a_negative_operand_is_not_a_decrement` and
  `an_adjacent_sign_pair_stays_a_step`.
- `crates/qcore-c-gateway/tests/unit/legacy_c.rs`: tokenizer and write-reader
  self-test `a_separated_sign_pair_is_not_a_step`; vector binding
  `token_step_adjacency_vectors_hold`.
- `crates/qcore-c-gateway/tests/vectors/token_step_adjacency.vectors.json`
  (8 + 4 rows), generated `proof/QCore/Vectors/TokenStepAdjacencyVectors.lean`.
- `proof/QCore/TokenStepAdjacency.lean`, `proof/AuditTokenStepAdjacency.lean`;
  `proof/QCore.lean` regenerated.
- `docs/agents/rules/5a.md` amended; `docs/agents/gateway.md` regenerated.

No change outside `crates/qcore-c-gateway`; no contract or lock.

## Theorems (`QCore.TokenStepAdjacency`)

The model is the tokenizer's fold (`lexStep` over `sign`, `blank`, `comment`,
`splice`, `other`) and the pair reader.

- `step_pair_implies_text_step`: the token reader only removes steps the old
  text reader saw.
- `an_unflagged_pair_reads_as_the_text_pair`: an unflagged pair (every
  synthetic token) reads exactly as before — the fail-closed default.
- `a_flagged_pair_is_never_a_step`.
- `a_splice_changes_nothing`, `splices_change_nothing`: a run of splices leaves
  the tokenizer state unchanged.
- `adjacent_signs_form_a_step`: from any state, a sign, any run of splices and
  the same sign emit an unflagged second sign that forms a step.
- `a_blank_separates_the_signs`, `a_comment_separates_the_signs`: from any
  state, the second sign is flagged and the pair is no step.
- `a_flag_needs_the_same_sign_and_a_gap`: an emitted token is flagged only if
  it is a sign, the previous token is the same sign and a gap was passed.
- `stepDecision_matches_isStepPair`, `a_lexed_pair_is_a_step_iff_no_blank`:
  the two vector tables' functions agree with the model.
- Generated: `step_pair_vectors_hold`, `lexed_pair_vectors_hold`.

`AuditTokenStepAdjacency.lean` prints the axioms of all 13: only `propext` and
`Quot.sound`. The model-to-Rust correspondence is a premise maintained by
review (constraint 28).

## Rust binding and controls

- `token_step_adjacency_vectors_hold` reads both tables: `step_pair` builds the
  pair from its inputs and calls `Token::is_step_pair`; `lexed_pair` runs the
  real `tokenize` over `-`, optional blank, optional splice, `-`.
- `a_separated_sign_pair_is_not_a_step` (tokenizer): `x - -1`, `x + +1`,
  `x -/**/-1`, `x -\n-1` and a directive between the signs are no step; `x--`,
  `++x`, `x-\<new-line>-`, `x---1` (two pairs) and `x- --z` are; a synthetic
  pair is a step; in `a - -b + -c * *d` only the second `-` is flagged. Write
  reader: `v = a - -2000` and `v = - -a` write `{v}`; `v = a--`, `v = --a` and
  a spliced `a-\<new-line>-` write `{a, v}`; the text-only `may_write_names`
  still reads `{a, v}` for `v = a - -2000`.
- Fixtures (`scalar_statement_forms.rs`, through Clang):

| Fixture | Base | Tip |
|---|---|---|
| `(void) llabs(offset - -2000);` | `Unknown`, step refusal | `Unknown`, `call to uncontracted function llabs` |
| `y = x - -1; z = x + +1; y = x -/**/-1;` (scalar locals) | `Safe` (rule 41 rescue) | `Safe` (classifier reads it) |
| `(void) llabs(offset--);` (control) | `Unknown`, step refusal | unchanged |
| `x--; x-\<new-line>-;` on a declared scalar (control) | `Safe` | unchanged |

The base column was measured on this worktree with the old `has_increment`
window restored by hand, then reverted.

## Verdict movement

No verdict lock, vector or expected outcome moved: the scoped gate's Rust suite
(every lock and corpus test of the reached crates) is the measurement, below.
One identity pin moved, not a verdict: `docs/reports/libc-reading-site-evidence/bindings.json`
binds the SHA-256 of `legacy_condition_desugar.rs` (anchor `fn
scalar_accessor_condition`, unchanged), and that file's synthetic `Token`
literal gained `separated_sign: false`. The digest alone is re-pinned, as
`720bbc0b0` and its predecessors did for the same manifest. The
census row (rd_kafka_offset2str, from SCALAR-STATEMENT-FORMS' driver) is a
corpus measurement this card did not run: the upstream Fluent Bit checkout under
`private/live-inputs/upstream/fluent-bit` is empty here. Prediction: that row's
leaf moves from the step refusal to the call refusals of `snprintf`/`llabs`; no
function's status moves, because `llabs` and `snprintf` stay uncontracted
calls.

## What stays open

- `TOKENIZER-STEP-ADJACENCY-OTHER-READERS` (registered): sixteen other
  text-only `["+", "+"] | ["-", "-"]` windows and `may_write_names` (condition, call-actual, index
  traversal, layout, typed-field and residual readers, rule 10a's refused-write
  frame) still read a separated pair as a step. Each is fail-closed (a refusal
  or a wider poison), so none is a soundness defect; each moves only with its
  own measurement (rule 10a forbids widening `may_write_names` unmeasured).

## Findings

- With only the step gate fixed, `scalar_effect`'s write reader turned a
  statement rule 41 admitted (`v = a - -2000`, `Safe`) into a
  `multiple scalar writes` refusal: the two readers must move together.
- The LLP64 scan reports one pre-existing hit in
  `tests/scalar_statement_forms.rs:40` (`typedef unsigned long x_size`, from
  `147e99f41`); the new fixtures add none.

## Files likely to conflict

`legacy_classify.rs`, `legacy_c.rs`, `legacy_condition_routes.rs`,
`legacy_tokens.rs`, the 39 files with one-line `separated_sign: false`
additions, `tests/unit/legacy_c.rs` (appended tests),
`tests/scalar_statement_forms.rs`, `docs/agents/rules/5a.md`, and the generated
`docs/agents/gateway.md` and `proof/QCore.lean`. A card that adds a new
`Token { text, line }` literal needs `separated_sign: false` after merge.

## Gate

Run through `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base
b5b08dea4 --out private/gate` (logs under the worktree's ignored `private/`).

| Run | Step | Exit | Counts |
|---|---|---|---|
| 1, on `834dda9ef` | submodules, fmt, Clippy | 0 | |
| | Lean (`check_lean_audits.py`, whole: `proof/QCore.lean` changed) | 0 | 657 audits |
| | Python | 0 | 922 tests |
| | Rust suite | 101 | 762 units, 11,116 passed, 4 failed, 25 ignored |
| | both reevaluation probes | 0 | |
| | gate | 1 | |
| fix | `cargo test -p qcore-c-gateway --test libc_reading_site_evidence --test reading_site_domain` after the re-pin | 0 | 6 + 1 passed |
| 2, on `8ef4d72e7` (`--out private/gate-2`) | submodules, fmt, Clippy | 0 | |
| | Lean (whole) | 0 | 657 audits |
| | Python | 0 | 922 tests |
| | Rust suite | 0 | 762 units, 11,120 passed, 0 failed, 25 ignored |
| | both reevaluation probes | 0 | |
| | gate | **0** | |

Run 1's four failures were all `reading-site: artifact reference mismatch:
legacy_condition_desugar.rs` (`libc_reading_site_evidence` 3,
`reading_site_domain` 1), the digest pin above. Windows-target Clippy
(`cargo clippy -p qcore-c-gateway --all-targets --target
x86_64-pc-windows-msvc -- -D warnings`) exit 0. LLP64 scan over the changed
tests: one pre-existing hit, none new.
