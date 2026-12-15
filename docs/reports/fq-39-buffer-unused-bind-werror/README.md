# FQ-39: BUFFER-UNUSED-BIND-WERROR

USER DIRECTION 2026-12-13: "Launch a card for the remaining named
followups." Card FQ-39, follow-up `BUFFER-UNUSED-BIND-WERROR` (effort S, area
runtime, triaged by FT-1). Base `004c14071`. Test commit `bfd6e309a`.

**Increment.** The follow-up was already discharged when the card started, by a
card that landed after it was recorded. `OWNED-FIELD-ROUTE-REACH` measured, in
its §5.4, that an unread `let n = 5;` on plain `source.buffer.v1` emitted
`int32_t s_n = INT32_C(5);` with no use, which `-Wall -Wextra -Werror` refuses.
Its report was added on 2026-09-19 (`c9bb0bcf0`). Card
`W48-QR-SCALAR-TYPES-R6` (`7b0fff4a2`, 2026-09-30), item 5
(`W48-QR-LOOP-BOUND-NAME-UNUSED-C`), then added the discharge the follow-up
names first: the composed route's `(void)` discard, applied to the plain buffer
route. That is `std_buffer_c_emit::emit_events` with `declared_scalar` and
`names_identifier`. It works on the emitted text. Each scalar that an event
declares (`Bind`, `CopyBind`, `Extent`, `Load`, `Convert`, `Compute`) gets
`(void) s_NAME;` when nothing later in its own C block names it. The follow-up
was never retired, because R6 did not know it existed.

The card adds no emitter change. It adds the missing regression control for
the forms the follow-up names and R6's tests did not cover. R6's
`unused_buffer_route_bindings_are_discarded_and_build` covered the unread
top-level `let`, an unread loop-body byte read and an unread conversion. It did
not cover the copy bind, the extent read or a top-level byte read.

## 1. Measurement at base

The first measurement used `quirin emit` from the primary checkout's
`target/debug/quirin`, built 2026-12-13, against base `004c14071`. Each probe
was then compiled with `clang -std=c11 -Wall -Wextra -Werror -pedantic -c`
(Clang 21, `/usr/lib/llvm-21/bin/clang`). The probes and their emitted C are
in `private/fq39/probe/`, which is worktree-private. These runs are
supplementary: the authoritative evidence is the in-tree test in §2, built
from this branch.

| Probe | Unread binding | `quirin emit` | `cc -Werror` | Discard emitted |
|---|---|---|---|---|
| `let.qr`, `minimal.qr` | `let n = 5;` (the follow-up's own reproduction) | 0 | 0 | `(void) s_n;` |
| `copy.qr` | copy bind `let m = n;` | 0 | 0 | `(void) s_m;` (none for `s_n`, which the copy reads) |
| `extent.qr` | `let e = extent(b);` | 0 | 0 | `(void) s_e;` |
| `load.qr` | `let x = b[0];` | 0 | 0 | `(void) s_x;` |
| `loopcopy.qr` | loop-body `let m = 3; let k = m;` | 0 | 0 | `(void) s_k;` |
| `acq2.qr` | `let c = bytes(2);` read only by `drop c;` | 0 | 0 | none needed: the drop reads `b_c` |
| `acq.qr` | `let c = bytes(2);` never dropped | 1 (`Q054`, live resources escape normal exit: `c`) | n/a | n/a: refused at check time |

An acquisition is always read by its release, and a missing release is the
`Q054` refusal, so no acquisition can be an unread C local. The follow-up's
"acquisition" case therefore has nothing to discharge, and the other three
forms are discharged by R6's scan.

## 2. What changed, file by file

- `compiler/tests/emitted_c_werror.rs`: one new test,
  `every_unused_binding_form_the_follow_up_names_is_discarded_and_builds`.
  The program acquires two buffers and leaves four bindings unread at the top
  level: a copy bind, an extent read, a byte read and the plain `let` that the
  copy reads. The test asserts exactly one `(void)` each for `s_m`, `s_e` and
  `s_x`. It asserts no discard for `s_n` (the copy reads it) or for the buffers
  `b_b` and `b_c` (their drops read them). The reference stream must be `7\n`.
  The program is built and run under the file's three `-Werror` builds (`-O0`
  and `-O2` with `-fsanitize=undefined,integer`, plus plain `-O2`), and each
  run must match the reference streams with exit 0. It is `#[cfg(unix)]`, as
  the other native-build tests in the file are. The negative control, a read
  binding that gets no discard, is the existing `a_read_binding_gets_no_discard`.

No change under `crates/*/src` or `compiler/src`. No verdict, lock, pin,
digest or emitted byte moves: the test only adds assertions over the current
emitter's output. No Lean change, because nothing semantic changed. The
discard is an emission detail with no verdict meaning, and R6 introduced it
without a Lean module.

## 3. What stays open

Nothing for this follow-up. The follow-up's second discharge, a route-level
refusal of an unused binding as a `Q051` condition, is not taken. The first
discharge already holds, and a refusal would now reject programs that build and
run correctly, which moves admissions with no soundness gain. No new follow-up
is registered.

## 4. Findings

- The follow-up was stale. It was recorded 11 days before
  `W48-QR-SCALAR-TYPES-R6` landed the discharge, and the ledger was never
  reconciled. R6's own record names `W48-QR-LOOP-BOUND-NAME-UNUSED-C`, not
  this id.

## 5. Files likely to conflict

`compiler/tests/emitted_c_werror.rs` (one test added before
`a_read_binding_gets_no_discard`), and the generated `docs/reports/INDEX.md`.

## 6. Gate

See `gate.json` in this directory and the table below.

| Step | Command | Exit | Notes |
|---|---|---|---|
| targeted | `gate_slot.py build -- cargo test -p qcore-compiler --test emitted_c_werror` (test link config) | 0 | 5 passed, 0 failed, the new test included; log `private/fq39/targeted.log` |
| scoped card gate | `gate_scope.py --base 004c14071 --out private/gate` at `17b50e8c6` | 0 | 6 steps: submodules 0, fmt 0, clippy-qcore-audit 0, clippy-qcore-compiler 0, python 0 (933 tests), rust-suite 0 (3 units, 12 passed: `rule_switch_entry_points`, `emitted_c_werror`, `proof_leg_digests`); no Lean step selected, no provider gate; log `private/fq39/gate.log` |
| Windows-target Clippy | not run | n/a | the new test is `#[cfg(unix)]` like its helpers, so the Windows target compiles no new code |
| LLP64 scan | `docs/development/windows-types.md` scan over `compiler/tests/emitted_c_werror.rs` | 0 | 0 counted, 0 found |
