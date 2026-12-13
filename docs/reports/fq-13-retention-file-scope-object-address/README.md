# FQ-13: RETENTION-FILE-SCOPE-OBJECT-ADDRESS

Card **FQ-13** (`RETENTION-FILE-SCOPE-OBJECT-ADDRESS`), base `bfdd25118`,
branch `card/fq-13-retention-file-scope-object-address`.

## Prediction (committed before implementation)

The change reads a retained actual `&G` (matched parentheses erased), `G` a
file-scope object of static (not thread) storage duration that the calling
function neither declares nor shadows, as rule 12t's static class. It only
removes `retention-undecided` refusals at such actuals; nothing is recorded
for them and no other actual is read differently.

- Pinned routes (corpus, system, slice, verdict locks): no status moves.
- Fluent Bit `src/flb_regex.c` `str_to_regex`: the `retention-undecided`
  leaves for `( & OnigEncodingUTF_8 )` and `( & OnigSyntaxRuby )` in the
  `global` holder disappear. The row stays non-Safe if another refusal stands
  (Onigmo's heap-kind releaser, rule 10h's Pending); any status move is
  attributed to this reading alone.
