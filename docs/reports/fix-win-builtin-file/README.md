# FIX-WIN-BUILTIN-FILE: Clang's target path separator rewrote `__builtin_FILE`

Base `704dff641`. The `windows (msvc-clang-analysis-1/2)` jobs of
`.github/workflows/ci.yml` have failed on every main run since the conf2
landing `9034c93cd`, which brought
[CONF-08](../conf-08-conf-gateway-file-transport/README.md). Linux passed.
This card was done on a Linux host with no Windows runner. The cause was
reproduced there under the MSVC target. No Windows pass is claimed: only the
next Windows run on main can confirm the fix.

## Failures

| Test | CI message |
|---|---|
| `qcore-c-gateway` lib `legacy_c::source_location::tests::a_declared_file_answers_builtin_file_with_its_spelled_input` | `static assertion failed due to requirement '__builtin_FILE()[3] == 47'` |
| `qcore-audit` `compile_options::units_without_a_declared_file_reject_constructs_they_cannot_answer` | `static assertion failed due to requirement '__builtin_FILE()[3] == '/''` |

Both units are spelled `src/unit.c`, and both assert the direct compile's
answer one character at a time.

## Cause: a soundness defect, not a test defect

CONF-08 gave a declared-file unit's frontend phases
`-fmacro-prefix-map=<stdin>=<spelled>`. In Clang (checked against the
`llvmorg-21.1.8` sources), that flag alone also turns on
`LangOptions::UseTargetPathSeparator`. `CompilerInvocation.cpp` sets it as
`!fno-file-reproducible && (ffile-compilation-dir || fmacro-prefix-map ||
ffile-reproducible)`. `clang --help` says the same: `-fmacro-prefix-map`
"Implies -ffile-reproducible". `Preprocessor::processPathForFileMacro`
(`PPMacroExpansion.cpp`) then runs after the remap, and `Expr.cpp`'s
`SourceLocExpr::EvaluateInContext` uses it for both FILE builtins. With the
option on, the remapped name passes through `llvm::sys::path::remove_dots` in
the target's style: `windows_backslash` under a Windows target, `posix`
otherwise.

A direct compile carries none of those four flags, because the closed
frontend-flag vocabulary (`qcore-audit` `compile_db::frontend_flag`) admits
none of them. So the direct compile answers the presumed name as spelled.
Measured with Clang 21.1.8 on this host:

| Spelled | Target | Direct compile | `-E -P` text with the map alone | with the map and `-fno-file-reproducible` |
|---|---|---|---|---|
| `src/unit.c` | `x86_64-pc-windows-msvc` | `src/unit.c` | `src\unit.c` | `src/unit.c` |
| `./src/unit.c` | `x86_64-pc-linux-gnu` | `./src/unit.c` | `src/unit.c` | `./src/unit.c` |
| `src//unit.c` | `x86_64-pc-linux-gnu` | `src//unit.c` | `src/unit.c` | `src//unit.c` |
| `src/unit.c` | `x86_64-pc-linux-gnu` | `src/unit.c` | `src/unit.c` | `src/unit.c` |

So the Windows failure was the gateway answering a value the direct compile
does not answer. The tests caught it. The same defect also existed on Linux,
for spellings with a `.` component or a doubled separator, and no test
covered that. Loosening the tests to accept `\` would have hidden it.

## Fix

`legacy_c::source_location::frontend_source_location_flags` (renamed from
`frontend_source_location_flag`) now returns the prefix map followed by
`-fno-file-reproducible`. `append_frontend_flags` appends both. With that
flag, `UseTargetPathSeparator` is off whatever else is given, as it is in
the direct compile. The remap is then the frontend's only difference, and it
rewrites only `<stdin>` (`replace_path_prefix` does no separator processing).
The flag has existed since Clang 15. An older Clang would reject the frontend
phase, which fails closed.

The decision table (`decide`) is unchanged, and so are its vectors. The
`all_presumed_main` check still compares each occurrence's line-marker name
with the spelling, which guards the direct side at run time.

**Lean** (`QCore.SourceLocationBuiltins`, new section): this section models
`useTargetPathSeparator` as Clang computes it and `processPath` with the
target-style rewrite as a free parameter `norm`. It proves:

- `direct_keeps_the_presumed_name`, `the_map_alone_turns_the_rewrite_on` and
  `the_gateway_keeps_the_rewrite_off` (each by `decide`), and
  `no_file_reproducible_wins`;
- `processed_answered_agrees_with_direct`: when the decision answers, the
  gateway's processed answer equals the direct compile's for **every**
  rewrite `norm`, so it covers both targets' styles;
- `the_map_alone_disagrees_with_direct`: the measured `./src/unit.c` POSIX
  witness shows why the map alone was unsound.

The audit prints axioms for all six theorems: `propext`, `Quot.sound` and
`Classical.choice` only, with no `sorry` and no project axioms.

Rule [11ab](../../agents/rules/11ab.md) now names the second flag and adds
"**do not** pass the prefix map without `-fno-file-reproducible`".

**Tests:**

- `only_a_declared_file_carries_the_prefix_map` pins both arguments.
- New `the_answer_keeps_the_spelling_without_target_separator_rewriting`
  asserts the direct answers for `./src/unit.c`, `src//unit.c` and
  `src/./unit.c`.
- The two CI tests are unchanged. They assert the direct compile's answer,
  which is now what the gateway answers on both hosts.

## Verdicts

No admission decision moves on any host, because `decide` and its inputs are
unchanged. What changes is the string value the frontend phases see for
`__builtin_FILE`/`__builtin_FILE_NAME`. On Linux it changes only for
spellings with a `.` component or a doubled separator, where the old value
was wrong. Pinned Fluent Bit and libevent sources hold no occurrence (CONF-08).
On Windows it changes from the backslash form to the spelling.

## Evidence (Linux host)

- **Windows simulated** with `QCORE_CLANG` set to a wrapper that adds
  `--target=x86_64-pc-windows-msvc`:
  - Base behaviour, with the flag swapped for a no-op in a scratch edit that
    was then reverted: `cargo test -p qcore-c-gateway --lib source_location`
    failed 5 of 21. Among them was CI's
    `a_declared_file_answers_builtin_file_with_its_spelled_input`, with the
    same `static assertion` panic. The others were the header-macro and
    `#line` renumbering controls, the new test, and the flag pin.
  - Natively on Linux, the same scratch edit failed the new test and the pin.
  - With the fix: 21 passed under both Clangs. `compile_options` passed 12 of
    12 under both.
- `cargo test -p qcore-audit --test configured_cli deferred_source_location`:
  1 passed.
- `gate_lean.py --module QCore.SourceLocationBuiltins --audit
  AuditSourceLocationBuiltins.lean`: passed.
- `gen_decision_vectors.py --check`: 70 files, passed.
- `gen_rule_docs.py --check`: 326 rule files, passed.
- `cargo fmt --check`: passed.
- `cargo clippy -p qcore-c-gateway -p qcore-audit --all-targets -D warnings`
  passed on the host target and on `--target x86_64-pc-windows-msvc`.
- LLP64 fixture scan: 0 counted.

## Not confirmed without a Windows host

- The simulation used Linux Clang with the MSVC target. On a Windows host,
  `replace_path_prefix` compares in the native (Windows) style, which is case-
  and separator-insensitive. That does not matter for `<stdin>`.
- The direct compile on a Windows host is taken to presume the main file
  under its spelling as given, which is what the simulation shows. The
  marked-stream check refuses any unit where it does not.
- Visual Studio's Clang on CI must accept `-fno-file-reproducible` (Clang 15
  or later). If it does not, the declared-file frontend phases fail, and the
  tests fail loudly rather than passing.
