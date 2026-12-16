# LOG-VSNPRINTF-OVERRUN-WITNESS: native witness of the cmetrics/ctraces log-buffer overrun

Card **LOG-VSNPRINTF-OVERRUN-WITNESS** (native-witness card, base main
`7fce426f2`). USER DECISION 2026-12-15: "Yup, we inject both two census and
implementation cards to the current cycle. launch them."

A minimal harness compiles the pinned, unmodified `lib/cmetrics/src/cmt_log.c`
and `lib/ctraces/src/ctr_log.c` (Fluent Bit `26af7778b`) under
AddressSanitizer, sets a non-NULL `log_cb`, and drives `cmt_log_error` /
`ctr_log_error` with a 300-byte message. Both produce an ASan
**stack-buffer-overflow, WRITE of size 1**, at the `buf[ret] = '\0'` store.
Controls with a 100-byte message exit clean. **No change under `crates/*/src`
or `compiler/src`; no verdict, lock, vector or pinned expectation moves.** One
route follow-up is registered.

## 1. The shape, per revision

```c
char buf[CMT_LOG_BUF_SIZE];                          /* 256 */
ret = vsnprintf(buf, CMT_LOG_BUF_SIZE - 1, fmt, args);
if (ret >= 0) { buf[ret] = '\0'; }                   /* cmt_log.c:52 */
```

`vsnprintf` returns the length the output *would* have had (C99 §7.21.6.5), not
the number of bytes written. For a formatted message of 256 bytes or more,
`ret >= 256`, so `buf[ret]` is a one-byte write past the 256-byte stack array.
`ctr_log_print` is byte-identical in shape (`CTR_LOG_BUF_SIZE` 256, the
`buf[ret]` store at `ctr_log.c:49`).

Checked with `git show` on the read-only checkout
`/home/cosmo/Documents/GitHub/fluent-bit`:

| Fluent Bit revision | `cmt_log.c` shape | `ctr_log.c` shape | Upstream fix? |
|---|---|---|---|
| `046accf6` (pinned) | present (`vsnprintf(..., CMT_LOG_BUF_SIZE - 1, ...)`, `buf[ret]`) | present | no |
| `66910c10` (pinned) | present | present | no |
| `26af7778b` (pinned; witness pin) | present | present | no |
| `11b1abf9c` (newest in checkout) | present | present | no |

`CMT_LOG_BUF_SIZE` and `CTR_LOG_BUF_SIZE` are `256` at every revision. The
whole-history `git log` for both files shows no change to the logging function
since each library was vendored (`cmt_log.c`: last touched by the `v0.5.2`
cmetrics upgrade; `ctr_log.c`: last touched by the `v0.2.1` ctraces upgrade),
and the shape is unchanged across all four revisions above. No upstream fix to
cmetrics or ctraces is present in the checkout.

## 2. Reachability

**Decisive gate: `log_cb` is never set.** Both functions return early at
`if (!ctx->log_cb) return;` before `vsnprintf`. In the vendored cmetrics and
ctraces, and in Fluent Bit core:

- `struct cmt` / `struct ctrace` are allocated by `cmt_create` / `ctr_create`
  with `calloc(1, sizeof(...))`, so `log_cb` starts `NULL`.
- A whole-tree search (`grep -rn log_cb lib/cmetrics lib/ctraces`, and for
  `->log_cb =` / `.log_cb =` across the repository) finds the field only
  *declared* (`cmetrics.h:54`, `ctraces.h:68`), *guarded* (`cmt_log.c:40`,
  `ctr_log.c:37`) and *called* (`cmt_log.c:56`, `ctr_log.c:53`). It is
  **never assigned** anywhere in cmetrics, ctraces, or Fluent Bit core. (This
  is unlike chunkio, where `cio->options.log_cb` *is* wired via
  `flb_storage.c:709` / `flb_fstore.c:492`; see
  W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH.)

So in Fluent Bit as shipped, `cmt_log_print` / `ctr_log_print` always return
at the guard, and the overrun is **not reachable**. The witness below drives
the function only because the harness supplies a non-NULL `log_cb`.

**Format arguments that could exceed 255 bytes (relevant only if a downstream
consumer sets `log_cb`).** The cmetrics call sites that interpolate
user-influenced strings are the metric-identity errors:

- `cmt_counter.c:110,128,147,154,173`, `cmt_gauge.c:102,120,137,154,171`,
  `cmt_untyped.c:109`, `cmt_summary.c:281` all log
  `"... %s_%s_%s"` with `opts.ns`, `opts.subsystem`, `opts.name`.
- Those three fields are set at `cmt_*_create`, and for decoded input they come
  straight from the wire: `cmt_decode_prometheus_remote_write.c:782,801`,
  `cmt_decode_opentelemetry.c:1644,1688`, `cmt_decode_prometheus.c:324`. A
  metric name of ~254 bytes makes the joined message exceed 255.

`ctr_log.c` has **no** in-library call site with a user-controlled-length
format argument (all ctraces log calls use literal format strings), so its
overrun would additionally require a downstream caller that both sets `log_cb`
and passes a long message.

## 3. Native witness

Harness and build script are under this report dir; build products are written
under `private/` and never committed.

| Piece | Where |
|---|---|
| cmetrics driver | [`harness/cmt_log_overrun_witness.c`](harness/cmt_log_overrun_witness.c) |
| ctraces driver | [`harness/ctr_log_overrun_witness.c`](harness/ctr_log_overrun_witness.c) |
| Build and run | [`scripts/build_and_run.sh`](scripts/build_and_run.sh) |
| Records | [`witness.json`](witness.json) (`quirin-log-vsnprintf-overrun-witness/1`) |

**Identity.** The pinned sources are read from Fluent Bit `26af7778b` by
`git archive` (the checkout is only read). SHA-256:
`cmt_log.c 24b55983…`, `ctr_log.c 80fd12cb…` (full digests in `witness.json`).
Compiler: Ubuntu clang 21.1.8. Flags: the real build's
`-D__CMT_FILENAME__=__FILE__` / `-D__CTR_FILENAME__=__FILE__` (from the
libraries' CMakeLists) plus `-fsanitize=address -fno-omit-frame-pointer -O0 -g`.
`ASAN_OPTIONS=abort_on_error=0:exitcode=99:detect_leaks=0`.

The harness reproduces the production precondition exactly: a context allocated
with `calloc(1, sizeof(...))` (as `cmt_create`/`ctr_create` do), with only
`log_cb` and `log_level` set, then the real public `cmt_log_error` /
`ctr_log_error` macro is invoked with `"%s"` and the payload.

### Results (4 runs)

| Scenario | Message | `log_cb` | Exit | ASan | Write site |
|---|---|---|---|---|---|
| `cmt_overrun` | 300 B | set | 99 | **stack-buffer-overflow, WRITE size 1** | `cmt_log.c:52` in `cmt_log_print` |
| `cmt_control` | 100 B | set | 0 | none | — |
| `ctr_overrun` | 300 B | set | 99 | **stack-buffer-overflow, WRITE size 1** | `ctr_log.c:49` in `ctr_log_print` |
| `ctr_control` | 100 B | set | 0 | none | — |

Trimmed ASan output for `cmt_overrun` (frames to the write site):

```
==ERROR: AddressSanitizer: stack-buffer-overflow ... WRITE of size 1 ...
    #0 ... in cmt_log_print lib/cmetrics/src/cmt_log.c:52:18
    #1 ... in main .../harness/cmt_log_overrun_witness.c:83:5
Address ... is located in stack of thread T0 at offset 332 in frame
    #0 ... in cmt_log_print lib/cmetrics/src/cmt_log.c:34
  This frame has 2 object(s):
    [32, 288) 'buf' (line 36)         <-- the 256-byte buffer
    [352, 376) 'args' (line 37)       <== offset 332 is past buf's end
SUMMARY: AddressSanitizer: stack-buffer-overflow lib/cmetrics/src/cmt_log.c:52:18 in cmt_log_print
```

`ctr_overrun` is identical with `ctr_log.c:49` / `ctr_log_print`. `buf` occupies
`[32, 288)` (256 bytes); `buf[300]` lands at frame offset `332`, one byte past
the buffer end, in the stack red zone. The controls (`ret = 100 < 255`) write
`buf[100]`, in bounds, and exit 0 with no report.

**What this establishes.** The out-of-bounds store is real and is exactly the
`buf[ret]` line the analyser flags: when `vsnprintf` reports a would-be length
`>= 256` and `log_cb` is set, `cmt_log_print` / `ctr_log_print` write one byte
past `buf`.

**What it does not establish.** Reachability in Fluent Bit. The witness sets
`log_cb` itself; in Fluent Bit `log_cb` is always `NULL` (§2), so the function
returns before `vsnprintf`. This is a function-level execution, not a Fluent
Bit pipeline run, and **not an upstream report**.

## 4. Verdict consequence

The analyser reports both stores as **Unknown** `FixedArrayWrite`
(bounds-range-not-contained: index `buf[0..2^31]` not contained in `[0,256)`).
Per AGENTS.md hard invariant 2, `Unsafe` is "only for a validated reachable
violation", and "a provisional `Unsafe` is never presented as an upstream
defect." Precedent: FQ-14's ASan/LSan witness and OTEL-PROTO-PHASE-B1 keep
their rows **provisional Unsafe** because they are allocation-failure paths
observed at function level, with reachability by source reading only.

**What would move these two rows to Unsafe on the route — and whether the
current route can carry it.**

1. **A reachable site with `ret >= 256`.** The route would need a caller that
   reaches `buf[ret]` with a formatted length `>= 256`. This requires (a)
   modeling `vsnprintf`'s C99 return as the *would-be* length (unbounded by the
   `size` argument), so `ret` is known to range up to `INT_MAX`, and (b) a
   custody/reachability link from a caller whose format arguments can exceed
   255 bytes (the decoded-metric-name sites in §2). The current
   `FixedArrayWrite` route sees only the unconstrained index range; it does not
   model `vsnprintf`'s return semantics and does not carry a caller-reachability
   witness, so **as it stands it cannot carry this to Unsafe.**
2. **The `log_cb != NULL` precondition.** Even with (1), the reachable
   violation requires `log_cb` set. In Fluent Bit it is provably always `NULL`
   (§2), so the reachable precondition **fails for the Fluent Bit artifact**.
   The sound verdict for Fluent Bit stays **Unknown** — not Unsafe — and the
   native witness, which supplies its own `log_cb`, does not change that.

So this card does **not** flip the rows. The witness confirms the defect exists
in `cmt_log_print` / `ctr_log_print` as a function, but neither the reachability
(no `log_cb` set in Fluent Bit) nor the route machinery (no `vsnprintf`-return
model, no caller witness on this route) supports an Unsafe for the analysed
artifact. Promoting the rows needs analyser code; it is registered as a named
follow-up (`LOG-VSNPRINTF-RET-OVERRUN-ROUTE`,
[integration-amendments.json](integration-amendments.json)).

**Reachability conditions, plainly.** The overrun fires only when *all* hold:
(i) `log_cb` is non-NULL on the context — never true in Fluent Bit as shipped;
(ii) `log_level` admits the call's level; (iii) the formatted message is
>= 256 bytes. The witness supplies (i) and (iii) directly; (ii) is satisfied by
setting `log_level` to `TRACE`.

## 5. Suggested upstream fix (not sent)

Minimal, local to each function. Either clamp the index to the last writable
slot:

```c
ret = vsnprintf(buf, CMT_LOG_BUF_SIZE - 1, fmt, args);
if (ret >= 0) {
    if (ret >= CMT_LOG_BUF_SIZE) {
        ret = CMT_LOG_BUF_SIZE - 1;   /* vsnprintf already truncated at 255 */
    }
    buf[ret] = '\0';
}
```

or let `vsnprintf` NUL-terminate and drop the manual store:

```c
/* pass the full size; vsnprintf always NUL-terminates when size > 0 */
vsnprintf(buf, sizeof(buf), fmt, args);
```

The second is simpler and removes the hand-written terminator entirely. The
same change applies verbatim to `ctr_log_print` with `CTR_LOG_BUF_SIZE`.
Presenting this upstream is the user's decision; nothing was contacted,
filed, or pushed.

## 6. Gate

Scoped card gate on implementation commit `d42611b30` (base `7fce426f2`):
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 7fce426f2 --out <worktree>/private/gate`,
record [gate.json](gate.json). The diff is prose-class only, so no Rust crate,
Lean module or provider is in scope.

| Command / Step | Exit | Counts / Notes | Log / Receipt |
|---|---|---|---|
| `gate_scope.py` (overall) | 0 | 3 steps passed, mode scoped | `private/gate.log`, `private/gate/gate.json` |
| `gate_scope.py` `submodules` | 0 | 1 submodule | `private/gate/submodules.log` |
| `gate_scope.py` `fmt` | 0 | clean | `private/gate/fmt.log` |
| `gate_scope.py` `python` | 0 | 933 tests, 0 skipped | `private/gate/python.log` |
| `gate_scope.py` `rust-suite` | n/a | not in scope (no crate reached) | none |
| `build_and_run.sh` (four native runs) | 0 | overrun runs exit 99 with ASan report; controls exit 0 | `private/witness/build/*.log` |
| `apply_amendments.py --check` | 0 | registers 1 | stdout |
| `build_docs_index.py` | 0 | 10 index files written | stdout |
| `check_report_hygiene.py` | 0 | clean | stdout |
| LLP64 scan over the two harness files | 1 | 10 `host-include` only (a native harness compiles against the real pinned headers, as in FQ-14); no spelling hazards. The landing `*tests*` scan does not reach these paths | stdout |

## Findings

- `log_cb` is never wired in cmetrics/ctraces or Fluent Bit core (§2), so the
  overrun is unreachable in production despite the real defect in the function.
  This is the load-bearing reachability fact and the reason the rows stay
  Unknown rather than becoming Unsafe.
- The two functions are structurally identical; the single witness method
  covers both.
- The LLP64 fixture scan over the changed report paths is clean apart from the
  expected `host-include` note on the native harness, which must compile
  against the pinned real headers (same as FQ-14).
