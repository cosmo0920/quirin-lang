# Windows types in fixtures (LLP64 notice)

Notice for anyone writing a test fixture, a synthetic C declaration or a card
test. Routed by [AGENTS.md](../../AGENTS.md#windows-types-notice). It states
no rule of its own: the authorities are gateway rules
[11q](../agents/gateway.md#constraint-11q) (integer widths are the analysing
Clang's, and plain `long` is read only under an LP64 target) and
[12u](../agents/gateway.md#constraint-12u) (an enumeration is the integer type
Clang states for it). This page says what those rules mean for a fixture that
must pass on Windows CI as well as on Linux.

## Why it matters

Windows CI analyses with Clang targeting `x86_64-pc-windows-msvc`, which is
LLP64. There, `long` and `unsigned long` are 32 bits, `size_t` is
`unsigned long long`, and an enumeration is `int`. Linux (LP64) gives `long`
64 bits and may give an enumeration `unsigned int`. A fixture spelled for
Linux can therefore bind a contract position on Linux and be withdrawn on
Windows. The withdrawal is fail-closed, so the test sees `Unknown` (with
`abi-unreadable-declaration` or `abi-parameter-type-disagreement`) and fails
only on Windows. Two rounds of Windows CI failures had exactly this cause:
[round 1](../reports/archive/language-and-tooling/windows-ci-plain-long-fixtures/README.md) (r42, 14 tests)
and [round 2](../reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/README.md) (r73, 8 tests).

## Spell these types this way

| C type in a fixture | At a contract position of | Spell it | Do not spell it |
|---|---|---|---|
| `size_t` | `usize` | `__SIZE_TYPE__`, or `host_abi::size_t_declaration!()` where the test already uses it | `unsigned long`, `typedef unsigned long size_t;` |
| `ssize_t`, `ptrdiff_t` | `isize` | `__PTRDIFF_TYPE__` | `long` |
| a 64-bit integer | `i64` / `u64` | `long long` / `unsigned long long` | `long` / `unsigned long` |
| an enumeration | `u32` | `typedef unsigned int E;` beside an untagged `enum { … };` holding the constants | `typedef enum { … } E;` (Clang gives it `int` on MSVC). A C23 `enum : unsigned int` is not read by the declared-ABI reader on either target |
| a libc callee (`calloc`, `free`, …) | any | declare it in the fixture text | a hosted `#include <stdlib.h>`; the UCRT headers are not read there |

`__SIZE_TYPE__` and `__PTRDIFF_TYPE__` are Clang's predefined macros, so the
preprocessed text the gateway reads carries the target's own type.
`crates/qcore-c-gateway/tests/support/host_abi.rs`'s `size_t_declaration!`
picks the spelling with `cfg(windows)` when the test is compiled. Plain `long`
is fine where no contract reads it, such as a local, a field the contract
reads only as bytes, or a subject function's own parameter; when in doubt,
use the spellings above. Each fixed fixture carries a one-line comment saying
why, and so should a new one.

## The shared memory-model fragment

Card [MEMORY-MODEL-COMPAT-LAYER](../reports/memory-model-compat-layer/README.md),
the third Windows CI round, adds one place that absorbs the LP64 and LLP64
difference: `crates/qcore-c-gateway/tests/support/memory_model.rs`.

- **`model_types!(size_t, ssize_t, ptrdiff_t, off_t, uint64_t, int64_t,
  enum NAME, offsetof)`** emits the typedefs of the table above, one line
  each, through `__SIZE_TYPE__`, `__PTRDIFF_TYPE__`, `long long` and
  `unsigned int`. The text is byte-identical under both models, so its line
  count is too. Import it (`use memory_model::model_types;`) and call it
  unqualified.
- **No header for `offsetof`.** Do not include `<stddef.h>` (or any other
  header) in front of lines a test pins. Clang's own `<stddef.h>` is
  target-branched: `max_align_t` takes 6 preprocessed lines on LP64 Linux and
  1 under the MSVC target. The analysis numbers the lines of the plain
  preprocessed text, so every later line moves up by 5 on Windows. Use
  `model_types!(offsetof)`, which is Clang's builtin.
- **Do not write expected line numbers.** Compute them from a marker. For
  example, `cross_unit_elements_released.rs`'s `body_line(k)` finds where a
  marker declaration placed instead of the body lands in the preprocessed
  text.
- **`Model`** gives Clang's spelling of `__SIZE_TYPE__` and `__PTRDIFF_TYPE__`
  per model, for signature constraints. `Model::HOST` is the only `cfg`
  branch, and it is in Rust, never in the C text.
- **Pinned text keeps its target.** Pinned verbatim production text
  (`tests/fixtures/fb_046accf6/`) was preprocessed for `x86_64-pc-linux-gnu`,
  which is recorded in the sibling `TARGET` file because the fixture's bytes
  cannot carry it. Tests read that text under the recorded target on every
  host (`under_fb_046accf6_target` in `tests/unit/ledger_transition.rs`, an
  explicit `--target=` from the closed vocabulary). Under the host's MSVC
  target it would be a different unit: Clang declares an implicit builtin
  `size_t` beside the fixture's, and route T refuses the result typedef. A
  recorded target that the gateway does not admit (it admits only LP64) or
  that Clang cannot accept makes the import fail. It never falls back to the
  host.

## Check before handing back or landing

```sh
git diff --name-only <base>...HEAD -- '*tests*' \
  | python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py --stdin
```

Exit 0 means nothing was counted. Exit 1 lists each hazard as
`path:line: [hazard] text (why)`. Callback literals need `--strict`. A line
carrying `llp64-scan: allow` suppresses a reviewed hit. The scan also counts
two memory-model hazards:

- `line-pin`: a line number written into an expected diagnostic of a test
  whose fixture text includes a header or branches on a host cfg.
- `pinned-target`: pinned verbatim text from the scan's reviewed
  `PINNED_VERBATIM` list, read without applying its recorded target or with
  no target record. The listed files are exempt from the spelling hazards,
  because their bytes are their identity.

The integrator runs the same scan over each card's tests at landing.

A simulated Windows run (`QCORE_CLANG` pointing at Clang with
`--target=x86_64-pc-windows-msvc`) reproduces these withdrawals on Linux; the
round 2 report describes it and the artifacts it cannot avoid. Only Windows CI
on main confirms a fix, and no report claims a Windows pass it did not observe.
