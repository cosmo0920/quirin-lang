# FQ-14-OTEL-PROTO-PHASE-B1-CALLER-PREDICTION: native witness of the two provisional Unsafe encoder rows

Card **FQ-14** (Batch D, base `bfdd25118`). Discharges the witness part of
`OTEL-PROTO-PHASE-B1-CALLER-PREDICTION` (recorded by OTEL-PROTO-PHASE-B1; its
caller part was discharged by OTEL-PROTO-NULL-CONDITIONAL-READING). New Lean
module `QCore.OtelEncodeFailureWitness`, audited by
`AuditOtelEncodeFailureWitness.lean`, bound to the native records by decision
vectors and a Rust test. **No change under `crates/*/src` or `compiler/src`;
no verdict, lock, vector or pinned expectation moves.**

## Increment paragraph

**FQ-14-OTEL-PROTO-PHASE-B1-CALLER-PREDICTION** (Batch D, base `bfdd25118`,
retires `OTEL-PROTO-PHASE-B1-CALLER-PREDICTION`; Lean
`QCore.OtelEncodeFailureWitness`; [report](README.md)). The two provisional
Unsafe custody rows OTEL-PROTO-PHASE-B1 left, ctraces `set_spans` and
`set_scope_spans`, now have a native witness. A driver compiles the pinned
`lib/ctraces/src/ctr_encode_opentelemetry.c` (Fluent Bit `66910c10`) unmodified
under ASan/LSan, calls both functions on a ctraces context, and fails the k-th
`calloc` whose caller symbolizes to `initialize_span` / `initialize_scope_span`.
In both rows, failing the first element returns `NULL` with the array still
held. A `--wrap` allocation ledger and LeakSanitizer each show it, and LSan
reports a direct 8-byte leak allocated at `set_spans:876` /
`set_scope_spans:984`, the rows' own lines. Failing the second element releases
the array. `set_spans` then ends clean, but `set_scope_spans` leaks the stored
scope span and its subtree, because it passes `scope_span_index - 1`. That leak
is a new finding, registered as `OTEL-SCOPE-SPANS-CLEANUP-COUNT`. The
uninjected controls end clean. Lean proves the failure-exit model: the first
failure leaks the array, a later failure releases it, the scope loop leaks
exactly one element, and `leaks_iff`. The six runs are recorded in
`witness.json`. `crates/qcore-contract/tests/otel_encode_failure_witness.rs`
checks every injected run against the vector rows the generated Lean module
proves, and refuses seven kinds of departing record. Rows stay provisional
Unsafe: this is an allocation-failure path observed at function level, not an
upstream report.

## Method

| Piece | Where |
|---|---|
| Driver (C) | [`harness/otel_failure_witness.c`](harness/otel_failure_witness.c) |
| Build and run | [`scripts/run_witness.py`](scripts/run_witness.py) |
| Records | [`witness.json`](witness.json) (`quirin-fq14-alloc-failure-witness/1`) |
| Model (Lean) | [`QCore.OtelEncodeFailureWitness`](../../../proof/QCore/OtelEncodeFailureWitness.lean) |
| Vectors | [`otel_encode_failure_witness.vectors.json`](../../../crates/qcore-contract/tests/vectors/otel_encode_failure_witness.vectors.json), generated `QCore.Vectors.OtelEncodeFailureWitnessVectors` |
| Binding (Rust) | [`otel_encode_failure_witness.rs`](../../../crates/qcore-contract/tests/otel_encode_failure_witness.rs) |

**Identity.**
- The encoder is the pinned copy that the B1 rows cite: SHA-256 `dbd81226…`.
  Its line 876 is `spans = initialize_spans(span_count);` and its line 984 is
  `scope_spans = initialize_scope_spans(scope_span_count);`.
- It comes from `private/live-inputs/build/cycle19/c-gateway-wave-pin`
  (checkout `66910c10a4d7`), which is only read.
- Compile flags are the encoder's entry in the pinned compile database, plus
  `-fsanitize=address -fno-omit-frame-pointer -O0 -g`. `-O0` keeps the static
  `initialize_*` functions out of line, so a caller name identifies the
  allocation.
- The 11 ctraces API sources are compiled the same way.
- The pinned production archives are linked: `libfluent-otel-proto.a`,
  `libcfl.a`, `libxxhash.a` and `libmpack-static.a`, each pinned by SHA-256 in
  `witness.json`.
- Compiler: Ubuntu clang 21.1.8.

**Injection.** `-Wl,--wrap` routes `calloc`, `malloc`, `realloc` and `free`
through a ledger, but only while the target function runs. A failure is
injected when the k-th `calloc`'s return address symbolizes to the element
allocator. Every injected run records `injected_caller`, and the Rust test
requires it to equal the element allocator.

**Two independent observations.**
- **Ledger:** whether the array (from `initialize_spans` /
  `initialize_scope_spans`) and the stored elements are still live when the
  function returns. The ledger stores addresses masked, so it is not itself a
  reference.
- **LeakSanitizer:** `__lsan_do_recoverable_leak_check()` right after the
  return, with `leak_check_at_exit=0`. Each run records the encoder frames of
  each reported leak.

## Results (6 runs, all exit 0)

| Scenario | Elements | Fails | Result | Array live | Elements live | LSan (encoder frames of each direct leak) |
|---|---|---|---|---|---|---|
| `spans_fail_first` | 1 | 1st `initialize_span` | NULL | **1** | 0 | **8 B: `initialize_spans:841` ← `set_spans:876`** |
| `spans_fail_second` | 2 | 2nd `initialize_span` | NULL | 0 | 0 | none |
| `spans_no_failure` (control) | 1 | none | array | 1 (custody to caller) | 1 | none after the caller's `destroy_spans` |
| `scope_fail_first` | 1 | 1st `initialize_scope_span` | NULL | **1** | 0 | **8 B: `initialize_scope_spans:947` ← `set_scope_spans:984`** |
| `scope_fail_second` | 2 | 2nd `initialize_scope_span` | NULL | 0 | **1** | **56 B: `initialize_scope_span:960` ← `set_scope_spans:994`** (+ 6 indirect: its spans array, span, status, events, links, attributes) |
| `scope_no_failure` (control) | 1 | none | array | 1 (custody to caller) | 1 | none after the caller's `destroy_scope_spans` |

**What this establishes.** Both B1 rows' leak is observed on a native execution
of the pinned code. The array acquired at :876 / :984 is held when the function
returns `NULL` (:891 / :1000) after a first-element allocation failure. The
B1 source reading is confirmed, and the guard's other side behaves as read for
`set_spans`.

**What it does not establish.**
- The path needs `calloc` to fail. Driving a real Fluent Bit pipeline was not
  attempted.
- Reachability through the public entry `ctr_encode_opentelemetry_create` is
  by source reading. It goes through `set_resource_spans` →
  `set_scope_spans` → `set_spans`, and the leak occurs before the callers see
  `NULL`.
- What those callers then do with the `NULL` (they store it with a nonzero
  count) is a separate source-reading hazard, registered as
  `OTEL-ENCODE-FAILURE-NULL-STORED`. It was not witnessed.
- The rows therefore stay **provisional Unsafe**, and nothing here is an
  upstream report.

## Theorems (`QCore.OtelEncodeFailureWitness`, audited)

- `first_failure_leaks_array`: on both loops, a failure at index 0 leaves the
  array held (the B1 rows' claim).
- `first_failure_leaks_no_element`: that exit holds no element.
- `later_failure_releases_array`: a failure at index `k > 0` releases the
  array.
- `spans_later_failure_leaks_nothing`: on `set_spans`, a later failure leaks
  nothing.
- `scope_later_failure_leaks_one_element`: on `set_scope_spans`, a later
  failure leaks exactly one stored element (the `- 1` count).
- `leaks_iff`: a failure exit leaks some allocation exactly when `k = 0` or the
  loop is `set_scope_spans`.
- Generated `QCore.Vectors.OtelEncodeFailureWitnessVectors`: four
  `array_leaked` rows and four `elements_leaked` rows, proved by `decide`
  (`*_vectors_hold`, `*_vectors_count`).

The audit prints 10 theorems. They use only `propext` and `Quot.sound`, with no
placeholders and no project axioms.

## Rust binding and controls

`crates/qcore-contract/tests/otel_encode_failure_witness.rs` (4 tests, all
pass). It reads `witness.json` and the vector file with `include_str!` and
checks the recorded runs; it does not rerun them.
- `native_witness_matches_lean_vectors`: each injected run matches the vector
  row for its `(loop, fail_index)`, by ledger and by LSan. It checks:
  - the result is NULL and the injection landed in the element allocator;
  - an array leak at the row's line occurs exactly when the model says;
  - the count of element leaks matches;
  - no other direct leak is present;
  - each vector row is witnessed exactly once;
  - both controls return custody and end clean;
  - the encoder SHA-256 matches the pin.
- `first_failure_rows_are_the_b1_rows`: the single direct leak of each
  first-failure run is allocated at :876 / :984.
- `vectors_match_model_mirror`: a Rust mirror of `arrayLeaked` /
  `elementsLeaked` agrees with the vector rows.
- `departing_records_are_refused` (negative controls). Each of these is refused:
  - a ledger claiming the array was released;
  - a hidden element leak;
  - LSan reporting nothing for a leaking run;
  - an injection that landed in `set_span`;
  - a leaking control;
  - a foreign encoder digest;
  - an unwitnessed vector row.

## What stays open

- `OTEL-PROTO-PHASE-B1-CALLER-PREDICTION` is retired: its remaining witness
  part is discharged here.
- New `OTEL-SCOPE-SPANS-CLEANUP-COUNT`: the natively witnessed second leak of
  `set_scope_spans`, a later-failure exit that leaks the last stored scope span
  (acquired :994, held at :1000). The B1 custody row names only :984, and
  whether the custody analysis reports the :994 obligation was not measured.
- New `OTEL-ENCODE-FAILURE-NULL-STORED`: by source reading,
  `set_scope_spans`, `set_resource_spans` and `create_export_service_request`
  store a failed `NULL` array beside a nonzero count, and the packer and the
  destroy path then read element 0 of `NULL`. `set_resource_spans` also does
  not check its own `initialize_resource_spans` result before it writes
  `rs[0]`, and `ctr_encode_opentelemetry_create` does not check `req`. Not
  witnessed.

## Findings

- LSan reported nothing in the first run, because the ledger's own copy of
  each address kept the leaked block reachable. The ledger now stores
  addresses masked, and the recorded runs are from that harness
  (`harness_sha256` in `witness.json`).
- The LLP64 fixture scan over the changed `*tests*` paths is clean. It reports
  `host-include` on the native harness: the harness is not a checker fixture
  and must compile against the pinned real headers.
- Symbolizing every allocation's caller makes each run slow: about 4 minutes
  for the six runs on a loaded host.

## Files likely to conflict

- `proof/QCore.lean` and `proof/AuditAll.lean` (generated: rerun
  `python3 scripts/gen_lean_roots.py`)
- `docs/reports/INDEX.md` (generated)

## Gate

Scoped card gate on tip `74cd19b98` (implementation `74906760a`, base `bfdd25118`):
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base bfdd25118 --out <worktree>/private/gate`,
record [gate.json](gate.json). It exited 1 only because its Lean step raced a
`check_lean_audits.py` run this card started at the same time in the same
`proof/.lake` (missing `.olean` errors, no proof error). That step was rerun on
its own on the same tree and passed.

| Command / Step | Exit | Counts / Notes | Log / Receipt |
|---|---|---|---|
| `gate_scope.py` `submodules` | 0 | 1 submodule | `private/gate/submodules.log` |
| `gate_scope.py` `fmt` | 0 | clean | `private/gate/fmt.log` |
| `gate_scope.py` clippy (5 targets incl. `qcore-contract --test otel_encode_failure_witness`) | 0 | clean | `private/gate/clippy-*.log` |
| `gate_scope.py` `lean` | 1 | concurrent-build race (see above), superseded by the rerun below | `private/gate/lean.log` |
| `gate_scope.py` `python` | 0 | 922 tests, 0 skipped | `private/gate/python.log` |
| `gate_scope.py` `rust-suite` | 0 | 14 units, 71 passed, 0 failed | `private/gate/rust-suite.log` |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` (rerun, alone) | 0 | 654 / 654 audits passed | `private/fq14-audits-2.log`, `private/fq14-lean-rerun.json` |
| `gate_slot.py lean -- python3 scripts/gate_lean.py --audit AuditOtelEncodeFailureWitness.lean` | 0 | 10 theorems, standard axioms only | `private/fq14-lean-3.log` |
| `gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-contract --test otel_encode_failure_witness -- -D warnings` | 0 | clean | `private/fq14-winclippy.log` |
| `run_witness.py` (six native runs) | 0 | 6 runs, all exit 0 | `private/fq14-witness/run-4/` |
| LLP64 scan over changed `*tests*` paths | 0 | 0 counted, 0 found | stdout |
| `gen_decision_vectors.py --check`, `gen_lean_roots.py --check` | 0 | 23 vector files; 733 modules | stdout |
| `apply_amendments.py --check` | 0 | retires 1, registers 2 | stdout |
| `check_report_hygiene.py` | 0 | clean | stdout |
