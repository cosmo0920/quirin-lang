# Opt-in `current` runs (Fluent Bit `046accf6`)

Script: [../scripts/run.sh](../scripts/run.sh) (the shared audit slot) around
[../scripts/opt-in-current.sh](../scripts/opt-in-current.sh) (copied unchanged:
`--monkey-linked`, `SOURCE_DATE_EPOCH=1767225600`, the side tree's user load
path and `opt_in_providers.py` selection, `--jobs 12`), over the prepared inputs
`private/fb-046accf6` of the primary checkout. Each side is a `git archive` of
its revision with its own `cargo build --release -p qcore-audit --bin
quirin-audit` (exit 0 each). Raw reports stay in this worktree's
`private/fq12/run-*` (not committed).

| run | tree | binary sha256 | started / finished (UTC, 2026-12-13) | exit | Safe / Pending / Unknown / Unsafe | access rows | alone | leaves | report sha256 |
|---|---|---|---|---:|---|---:|---:|---:|---|
| base | `bfdd25118` | `6ebf6dd5…` | 19:42:50 / 20:53:53 | 0 | 1,163 / 7 / 3,613 / 21 | 2,078 | 228 | 8,755 | `d31b02a2…` |
| tip 1 (rule 61a (1)) | `2c7f8cad0` | `465b8a63…` | 19:42:52 / 20:53:53 | 0 | 1,163 / 7 / 3,613 / 21 | 2,078 | 228 | 8,753 | `08ed9b65…` |
| **tip 2** (rule 61a (1)+(2)) | `1392538d8` | `2e08a641…` | 22:45:03 / 23:40:44 | 0 | **1,166 / 7 / 3,610 / 21** | **2,075** | **225** | **8,746** | `d4387037…` |

Tip 1 moved no row: the three compressor rows kept the gate's refusal because
the shared record reader refuses the writer's whole body (its nested
`struct { … } msetw_firstmsg;`). Tip 2 adds rule 61a (2).

Console dependency lines: base and tip 1 `1163 Safe row(s): … 559 on a declared
assumption …; 807 declaration(s) consulted (87 validated, 50 partly
validated)`; tip 2 `1166 Safe row(s): … 562 on a declared assumption …; 807
declaration(s) consulted`. `refuted contracts: 0` on all three.

Files: `totals-*.json` (`scripts/totals.py`), `moved-rows-base-tip2.jsonl`
(`scripts/moved.py`), `changed-rows-base-tip{1,2}.txt`
(`scripts/changed_rows.py`); the three scripts are
CG10-OWNED-OUT-PARAMETER-MEMBER-SLOT's, copied unchanged.
