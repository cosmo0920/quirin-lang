# W43-LIBC-ABI-READER-SHAPES (remaining discharge)

USER DECISION 2026-12-03: "launch the four queued cards and the census".
Base `129cd0eb9` (origin/main after two rebases from the brief's `6912ac342` via `894306418`); prediction `d873c5501`; semantic commit
`e37b94c3c`; census-test fix `86a0eb04d`. Gateway rule 12u amended in place (reserved id 137 unused);
contract specification C04.1 items 3-5; Lean `QCore.TransparentUnionReader`.

## What changed

**Transparent unions of object pointers.** glibc's `<sys/socket.h>` under
`__USE_GNU` spells the address parameter of `bind`, `connect`, `sendto`
(`__CONST_SOCKADDR_ARG`) and of `accept`, `accept4`, `getsockname`,
`getpeername`, `recvfrom` (`__SOCKADDR_ARG`) as an untagged union with
`__attribute__ ((__transparent_union__))`. Before the card the reader recorded
neither typedef (the attribute after the name is outside every typedef shape
it read), so every such declaration was `abi-unreadable-declaration`.

Now `read_aggregate_typedef` *nominates* an untagged union typedef followed by
exactly that attribute (`TypedefTarget::TransparentUnion`). At a parameter
only, the name is collected in the same two-phase read rule 12u's enumeration
probe uses (`AbiAgreement::read`), and `legacy_transparent_union.rs` asks
Clang's AST for the analysed unit with `-ast-dump-filter NAME`
(`typed_access_path::analysed_unit_declarations`, a new shared item). It
admits when Clang shows exactly one `TypedefDecl NAME`, the one untagged
complete `RecordDecl` it owns (`tagUsed: union`), exactly one
`TransparentUnionAttr`, and members whose printed types are all
`[const ](struct|union) TAG *[restrict]` with one pointee constness (a bare
tag declaration a member introduces, as in glibc's `__SOCKADDR_ARG`, is
stepped over). It projects to `ptr<const, u8>` or `ptr<mut, u8>`, the
spelling the same parameter has without `_GNU_SOURCE`. A transparent-union
argument is passed as its first member (GCC, `transparent_union`).

Everything else refuses as before: no member, a non-pointer, `void *`,
`char *`, function or multi-level pointer member, a `volatile` pointee, mixed
pointee qualification, a member spelled through a typedef name (Clang shows a
`desugaredQualType`), no attribute, any other child of the record (another
attribute, a nested definition), a typedef Clang does not show exactly once,
a failed launch, a further typedef name for the union, a pointer to it, and
every result (a function returns the union itself). Outside the two-phase
read (`declares_object_pointer_result`, `declared_type_id`) no oracle is
installed, so the union is never read there.

**Leading `__extension__`.** `read_declaration` drops one `__extension__`
that is the first word of a declaration starting the unit or following `;`,
`{` or `}`. Interior or repeated occurrences stay an unread word. glibc's
`strtoll`, `strtoull` and `atoll` declarations are now read; `strtoll` and
`strtoull` were already declared (SLOT-MOVE-AND-INTERIOR-BORROW) and
withdrawn in every unit.

**The `va_list` decision.** The entry's `va_list` claim is stale: card
W44-LIBC-RESIDUALS added the parameter-only `va_list` spelling and declared
`vprintf`/`vsnprintf`. What stays refused is recorded in C04.1 item 3 and the
rule: a `va_list` result, a pointer or array of one, and a name typedef'd
twice to different target words. Reasons: the builtin's lowering is
target-dependent (array-decayed pointer on x86-64 SysV, a structure on
AArch64, `char *` under MSVC), so no pointer or result spelling would be
faithful across the targets C consumers read; no custody can be written on
it; and the one measured remaining blocker (`rd_kafka_error_new_v` in
`rdkafka_error.c`, and so `rd_kafka_metadata_new_topic_mockv_internal`) is
the duplicate-typedef reading, tracked as `ABI-DUPLICATE-TYPEDEF-READING`.

**Declarations** (`providers/quirin-provider-libc/contracts/libc/socket.qv`,
section `Card W43-LIBC-ABI-READER-SHAPES`; flexible, trusted POSIX/glibc
assumptions): `bind`, `connect`, `sendto`, `recvfrom`, `getsockname` (every
parameter borrowed, `resource_return_none()`), `accept` and `accept4` (every
parameter borrowed, `resource_return_owned(sentinel)` of the `descriptor`
kind, as `socket`; `close` releases it). `accept4` is added beside the
brief's six because it is the same shape and LIBC-GAP-DECLARATIONS recorded
`mk_socket_accept` blocked by it alone. `getpeername` was already declared.
NOT CLAIMED: bytes written through `addr`, the read of `*addr_len`,
connection state, partial transfers, `errno`. Lock diff:
`contract-inventory.lock` (`libc/socket.qv` 14 -> 21 declarations, 84 -> 135
clauses) and `contracts.lock` (seven flexible entries, `quirin-audit pin
--crate quirin-provider-libc --function …` at the 046accf6 checkout).

## Tests

* `legacy_transparent_union.rs` unit tests: the admission vectors, row for
  row with `QCore.TransparentUnionReader.vectors`; the member grammar (4
  admitted, 16 refused spellings); Clang JSON reading (exact name, owned
  record, typedef sugar, other children, a bare introduced tag, a defined
  nested tag, two typedefs); the oracle's no-answer default.
* `tests/abi_enum_const_pp.rs` (census, real Clang): const and mutable
  unions admitted and the other constness refused; a single-member union
  over a union pointee; seven refused member shapes; no attribute, a chained
  typedef, a pointer to the union and a result refused; `__extension__`
  leading, after a declaration, interior and doubled.
* `tests/libc_gap_declarations.rs` (glibc headers, `_GNU_SOURCE`, Linux GNU
  only): one pass-through caller per new or newly readable call
  (`bind`, `connect`, `sendto`, `recvfrom`, `getsockname`, `getpeername`,
  `accept`, `accept4`, `strtoll`, `strtoull`) is `Safe`; without the section
  the seven new names stay uncontracted; an accepted descriptor never closed
  is not `Safe`, and a use after its close is a `UseAfterClose` candidate.

Fixtures name only record pointers, `int`, `unsigned int` and `long long`,
whose readings agree under LP64 and LLP64; the glibc-header tests are under
the existing `cfg(all(target_os = "linux", target_env = "gnu"))`.

## Lean

`QCore.TransparentUnionReader` (`AuditTransparentUnionReader.lean`):
`an_admitted_union_is_one_pointer_exactly`, the refusal theorems (no
attribute, not a union, no member, a non-pointer member, mixed
qualification, every result), `a_parameter_projection_is_one_depth_one_pointer`,
`constness_cannot_be_bought`, `the_vectors_hold`, the glibc
`bind`/`getpeername` agreement controls, and for `__extension__`
`a_leading_extension_reads_the_rest`, `the_step_only_adds`,
`an_extension_not_at_a_declaration_start_refuses`,
`a_second_extension_refuses`, `an_interior_extension_refuses`.

## Measurement (UNFINISHED: frozen before the tip run)

Only the base side of the opt-in `current --monkey-linked` route completed,
at the original base `6912ac342` (release binary built from its own `git
archive`; run 2026-12-03T07:15:54Z-08:07:07Z, exit 0): 181 units, **1,223
Safe / 8 Unsafe / 3,571 Unknown / 2 Pending**. The route covers library
units (cmetrics, librdkafka, monkey, ...) and two `src/` units, so the
`flb_network.c` rows the prediction named are **not on this route** (the
prediction was written from a tree-wide grep; it is wrong on those rows and
is left as committed). Base rows naming the card's callees (8):

| unit | function | base leaf on the card's callee | other leaves |
|---|---|---|---|
| monkey `mk_socket.c` | `mk_socket_accept` | uncontracted `accept4` | 0 |
| monkey `mk_socket.c` | `mk_socket_bind` | uncontracted `bind` | 0 |
| monkey `mk_socket.c` | `mk_socket_ip_str` | `getpeername` withdrawn (abi-unreadable-declaration) | 2 |
| monkey `mk_socket.c` | `mk_socket_open` | uncontracted `connect` | 4 |
| monkey `mk_net.c` | `mk_net_fd_connect` | uncontracted `connect` | 2 |
| librdkafka `rdkafka_mock.c` | `rd_kafka_mock_broker_listen_io` | uncontracted `accept` | 3 |
| librdkafka `rdkafka_mock.c` | `rd_kafka_mock_broker_new_listener` | uncontracted `bind` in branch condition | 10 |
| librdkafka `rdkafka_offset.c` | `rd_kafka_offset_file_read` | `strtoull` withdrawn (abi-unreadable-declaration) | 12 |

Expected at the tip, not measured: `mk_socket_accept` and `mk_socket_bind`
are the only rows whose sole leaf is the card's callee (candidates for
Unknown -> Safe, credited to the `accept4`/`bind` declarations); the other
six lose that leaf and keep their others. The tip run, the fluent-bit-system
route on both sides and the re-measurement on the rebased bases
(`894306418`, `129cd0eb9`) were stopped at the integrator's freeze
(USER DECISION 2026-12-03) before they started; the integrator's landing
gate measures instead. Pinned routes (`quirin-audit measure --declared`)
cannot run on this host; nothing is recorded for them.

## Gate (UNFINISHED: replaced by the integrator's r123 landing gate)

* Scoped gate at the pre-rebase tip (`--base 6912ac342`): fmt, Clippy,
  submodules, both reevaluation probes, Lean (576 audits passed), Python
  suite and the Rust suite ran; Rust suite `731 units, 777 summaries; 10756
  passed; 2 failed; 25 ignored` (`private/gate/rust-suite/`). Failures:
  `qcore-compiler::test::std_socket_inet`
  (`this_card_reserves_no_word_and_its_address_rule_collides_with_nothing`)
  was this card's: the census asked the address host rule about the window
  after `fn` in the new `extern fn bind(fd: i32, ...)`; fixed in
  `86a0eb04d` (a declared name is never a statement head), 36/36 pass.
  `qcore-audit::test::libcurl_user_crate_versions`
  (`the_libcurl_ranges_follow_the_audited_curlver_header`, Safe vs expected
  Unknown) is the known host-dependent libcurl test (this host now has the
  libcurl headers; the fix is queued as r123's CALL-BOUNDARY-ACCEPTANCE-HARNESS
  libcurl test fix); not touched by this card. The provider step was
  stopped by the first rebase instruction before finishing. The gates
  started at `894306418` and `129cd0eb9` were stopped at the freeze before
  their Rust suites ran.
* Targeted: `cargo test -p qcore-c-gateway --test abi_enum_const_pp
  --test libc_gap_declarations` 12 + 10 passed; the
  `legacy_transparent_union` unit tests pass.
* Windows-target Clippy (`--target x86_64-pc-windows-msvc --keep-going -D
  warnings`, `private/win-target`): exit 0 at the pre-rebase tip, at the
  `894306418` rebase and at the final `129cd0eb9` rebase.
* Windows simulation (QCORE_CLANG wrapper adding
  `--target=x86_64-pc-windows-msvc`, `Model::HOST` forced to `Llp64` in an
  extracted copy only): `abi_enum_const_pp` 12/12 and the gateway lib
  filters `transparent_union declared_abi enum_projection` 7/7, at the
  pre-rebase tip and at the `894306418` rebase (not rerun at `129cd0eb9`).
  `libc_gap_declarations` is `cfg(linux, gnu)` and compiled out on Windows.
* `providers/contracts.py sync` exit 0 after `quirin-audit pin --crate
  quirin-provider-libc --function accept ... sendto` (seven flexible lock
  entries); the LLP64 fixture scan over the changed tests exits 0.

## Boundaries and follow-ons

* The native-library header reader (`qcore_core::native_library_header`)
  reads raw headers without Clang, so it still refuses the transparent union
  (amended into `NATIVE-HEADER-ABI-ENUM-CONST-PP`).
* `atoll` is now readable but undeclared; declaring it is a one-line
  borrowed/none contract, not done here (outside the brief's list).
* Pinned routes (`quirin-audit measure --declared`) cannot run on this host;
  nothing is recorded for them.

## Increment paragraph

**W43-LIBC-ABI-READER-SHAPES** (USER DECISION 2026-12-03; gateway rule 12u amended in place; contract specification C04.1 items 3-5; Lean `QCore.TransparentUnionReader`; [report](../../reports/w43-libc-abi-reader-shapes/README.md)). The declared-ABI reader reads a GNU transparent union at a parameter from Clang's AST for the analysed unit: an untagged `typedef union { … } NAME __attribute__((__transparent_union__))` is nominated lexically, and admitted when Clang shows the owned union record, exactly one `TransparentUnionAttr` and members that are all `[const] struct|union TAG *` of one pointee constness, as `ptr<const, u8>` or `ptr<mut, u8>` (glibc's `__CONST_SOCKADDR_ARG` / `__SOCKADDR_ARG` under `_GNU_SOURCE`). Every other union shape, a result, a pointer to the union and a further typedef name refuse as before. One `__extension__` as a declaration's first word is dropped, so glibc's `strtoll`/`strtoull` are read. `va_list` stays as W44-LIBC-RESIDUALS left it (decision recorded: no result, pointer, array or duplicate-typedef reading). `quirin-provider-libc` declares `bind`, `connect`, `sendto`, `recvfrom`, `getsockname`, `accept` and `accept4` (the last two return an owned descriptor or -1); `getpeername` is no longer withdrawn under `_GNU_SOURCE`. Measurement unfinished at the r123 freeze: base `6912ac342` opt-in 1,223 / 8 / 3,571 / 2 Pending with 8 rows naming the card's callees, two of them (`mk_socket_accept`, `mk_socket_bind`) by that leaf alone; the tip was not measured. Retires W43-LIBC-ABI-READER-SHAPES and W43-LIBC-GETPEERNAME-SOCKADDR-UNION; amends NATIVE-HEADER-ABI-ENUM-CONST-PP.
