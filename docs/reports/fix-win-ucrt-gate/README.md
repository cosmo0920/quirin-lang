# FIX-WIN-UCRT-GATE: the standing gate at base 243d6bb1b

Card FIX-WIN-UCRT-GATE, base `243d6bb1b` (main). The repository owner's Windows
commits (`c6975ec6b` getaddrinfo/freeaddrinfo and the ForStmt initializer,
`fe9087ae6` LLP64 + clang-cl + Win32 audit, `440872c7f`..`b0aacb298` Windows
prepare, `243d6bb1b` UCRT ABI + Win32 libc contracts) left the standing gate
red. This card makes it green without reverting any of that work: each failure
is classified as (a) a pin of behaviour the owner deliberately changed, updated
here, or (b) a regression, fixed in code or records.

## Base measurement

- Rust suite (`run_test_binaries.py`, build lane), base `243d6bb1b`: 814 units,
  858 summaries; 11,558 passed; **104 failed**; 27 ignored.
- Python suite (`QUIRIN_LANDING_GATE=1`, short lane): 938 tests, **4 failed**.
- `python3 providers/contracts.py check`: exit 1, stale load-path manifest.

## Failures by cause

| # | Cause | Failing tests | Class | Action |
|---|---|---|---|---|
| 1 | `fe9087ae6`'s sync ran on a CRLF Windows checkout: `contract-load-path.json` pins `fluent_bit/instance_registry.qv` at the SHA-256 of its CRLF bytes (`816edd28…`, exactly LF→CRLF of the committed LF file), so every load-path read fails QI014; the same sync recorded CRLF digests for 70 fluent-bit and 3 libc modules in the inventory locks | 90 Rust tests (contract_views ×14, user_contract_plugins ×20, library_version_* , contract_inherit_*, qcorec contract_load_path, libcurl plugin, rule37_switch child, outer_candidates, …); `contracts.py check` | (b) | `providers/contracts.py sync` (52060c350): LF digests restored; every changed digest verified equal to the CRLF digest of the LF file, no clause/contract count changed. `.gitattributes` `*.qv`/`*.qcore` `eol=lf` (205b89501) so a Windows sync pins the Linux digests |
| 2 | `fe9087ae6` added `libc/win32/win32_handles.qv` and `fluent_bit/plugins/win32/in_winevtlog.qv` to the resource views (168) but not to `cycle19-resource-contracts.json` (166) | neighbours, prod_contracts, contract_loader ×3 (166/168, 1277/1307 declarations), provider_selection ×2 | (b) | Both modules added to the manifest in load-path view order (524fe81bf), the owner's own `d861b75a6` precedent |
| 3 | `c6975ec6b` appended getaddrinfo/freeaddrinfo inside the W43-LIBC-ABI-READER-SHAPES section of `socket.qv` | libc_gap_declarations ×4 (missing `c_getaddrinfo`/`c_freeaddrinfo` callers) | (b) | `// ## Address lookup` section marker; the reader-shapes section ends at the next `// ## ` marker; the drift self-test inserts inside the section (968b2d317). Inventory lock and `libc_gap_declarations.verdicts.lock` resynced: `contracts_sha256` only, 86 cases, no verdict changed |
| 4 | The descriptor binding refuses freeaddrinfo's heap-kind release (and getaddrinfo's out parameter) against descriptor records, by design (an unbindable shape is an error) | descriptor_contract_binding `pinned_real_runs_contradict_no_landed_contract` | (a) | The pinned real-run test binds `socket.qv` before the address lookup section; new `the_address_lookup_section_is_refused` pins the refusal on the whole module (968b2d317). Follow-up ADDRINFO-RESOURCE-KIND |
| 5 | `243d6bb1b` reads `__stdcall`/`__fastcall` like `__cdecl` | loader_abi `the_admission_and_refusal_table_decides_row_by_row` (`__stdcall` row now Agreed) | (a) | Row repinned Agreed; rows added for `__fastcall`, a kept parameter disagreement, two conventions (refused), `__stdcall` + ordinary `long` (refused) (bc988bc33) |
| 6 | `fe9087ae6` admits LLP64 targets; ILP32 refusal text changed | cg30_dialects_flags_types `a_unit_selecting_a_non_lp64_target_is_refused_by_the_gateway` | (a) | ILP32/`-arch` rows keep the refusal under the new text; the `x86_64-pc-windows-msvc` row now asserts the unit passes admission (bc988bc33) |
| 7 | `fe9087ae6` placed Win32 names in the libc crate; the placement test requires every declared name to be in the generated glibc list | python `test_libc_functions_are_declared_only_in_the_libc_crate` | (a) | Hand-maintained `providers/quirin-provider-libc/win32-names.txt` (21 names), unioned by `contract_corpus.libc_names`, so no other crate may declare one (2ac33756a) |
| 8 | `fe9087ae6` added `tests/win32_llp64_contracts.rs` without a verdict lock (user decision 3) | python `test_gateway_integration_test_enrollment`, `test_cli_check_passes`, `test_g_new_unenrolled_gateway_test_file_refused` | (b) | `verdict_lock_matches` records the suite's four cases; lock synced by `gateway_verdicts.py sync` (c834e39fb) |
| 9 | `fe9087ae6` added the two Win32 modules without `CONTRACTS` index entries in their crates (provider workspace, not in the root base run; found by the scoped gate's provider step) | `index_is_exactly_the_contract_tree` in quirin-provider-fluent-bit (and libc, hidden behind cargo's stop at the first failing crate) | (b) | Entries added in tree order (bfd5d28d2); provider workspace `--no-fail-fast`: 237 passed, 0 failed |

The base run's remaining failing units (rule37_switch, cycle19_current_command,
current_cli, …) were QI014 in a child process or a load; they pass after row 1.

## Lean parity

- `QCore.MsvcAbiReader` (bc988bc33, 7cd268714): `conventionOf` reads one of
  `__cdecl`/`__stdcall`/`__fastcall` as preserving and two as refused
  (`one_x64_ignored_convention_preserves`, `an_x64_ignored_convention_keeps_all_disagreements`,
  `two_conventions_refuse`); `readPlainLong` reads plain `long` at the unit's
  width (`lp64_long_keeps_its_reading`, `llp64_long_cannot_buy_a_64_bit_width`,
  `an_unknown_long_width_refuses`); `int64_and_long_long_compose` for the UCRT
  duplicate `size_t` typedefs. The module text no longer claims ordinary `long`
  keeps an LP64-only premise.
- `QCore.SourceReviewForIncrementOrder` (54fdf598c): `c6975ec6b`'s exit join
  with the state after the initializer: `for_exit_sound`,
  `init_write_reaches_exit`, `body_only_write_never_reaches_exit`,
  `before_join_refused_the_init_probe`, `body_only_probe_stays_refused`.
- The `__declspec(...)` removal `243d6bb1b` added to `read_declaration` is not
  reached: the specifier prefix is read back from the function name and stops
  at a parenthesis, so a leading `__declspec(...)`, known or unknown, was never
  part of it (base behaviour). The loader_abi rows pin both spellings Agreed;
  no Lean claim is made for the dead step (follow-up DECLSPEC-PREFIX-PAREN-SKIP).

Both audits pass with no `sorryAx` and no project axioms.

## Verdicts moved toward Safe (owner's changes, flagged, not introduced here)

1. `__stdcall`/`__fastcall` declarations move from Withdrawn(UnreadableDeclaration)
   to Agreed, so a contract binds where it was withdrawn (Unknown → possibly
   Safe). Discharged by the 64-bit-only admission (`DialectTargetIdentity.admit_iff`)
   and `MsvcAbiReader.one_x64_ignored_convention_preserves`.
2. LLP64 units are admitted (formerly refused as Unknown); new Safe rows
   `balanced_heap`, `balanced_winevtlog` in `win32_llp64_contracts.verdicts.lock`,
   resting on the flexible Win32 contracts (trust boundary 28) and
   `readPlainLong`.
3. `c6975ec6b`: a `for` initializer's write now reaches the post-loop use on
   the source-review row (`for_init_proves_post_loop_use…`), Unknown → Safe on
   that row; discharged by `for_exit_sound`.
4. getaddrinfo/freeaddrinfo are contracted (formerly uncontracted calls); no
   verdict in `libc_gap_declarations` moved.

None of the base pinned verdicts were repinned toward Safe by this card: the
verdict-lock diffs are a contract digest (libc_gap) and a new lock (win32).

## Follow-ups

- ADDRINFO-RESOURCE-KIND: freeaddrinfo releases a `heap`-kind object, so
  `free(res)` would discharge a getaddrinfo list and `freeaddrinfo` would
  accept a `malloc` result; the recorder observes a distinct `addrinfo`
  identity that no contract kind spells, so the descriptor binding cannot
  check the pair.
- DECLSPEC-PREFIX-PAREN-SKIP: `read_declaration` skips every parenthesized
  annotation before a declaration (`__declspec(...)`, `__attribute__((...))`);
  243d6bb1b's removal list is unreachable, and whether an annotation there can
  change a projected width (e.g. `mode(...)`) is unchecked.

## Gate

The card closes on the scoped card gate (`scripts/gate_scope.py --base
243d6bb1b`), the full Rust workspace suite and the Python suite on its tip;
their exits and counts are in the card's hand-back, logs under the worktree's
`private/` (not committed).
