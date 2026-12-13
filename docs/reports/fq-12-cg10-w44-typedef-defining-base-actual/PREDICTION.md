# FQ-12 (CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL): prediction

Committed before any implementation commit. Base `bfdd25118` (main).

**What was known when this was written.** The follow-up's three rows
(`rd_kafka_msgset_writer_compress_{gzip,lz4,snappy}`, Fluent Bit `046accf6`,
`lib/librdkafka-2.15.0/src/rdkafka_msgset_writer.c:1039-1129`) take the writer
as a formal `rd_kafka_msgset_writer_t *msetw`, where the alias is the defining
`typedef struct rd_kafka_msgset_writer_s { ... } rd_kafka_msgset_writer_t;`
(`:50-94`). Rule W44's pointer-read recogniser (`legacy_call_argument_access.rs`,
`pointer_read`'s `B->F` arm) asks the shared declaration reader for `B`'s type,
which answers `Opaque` for every defining alias (kept byte for byte since card
ABI-TYPEDEF-ADDRESS-OF-MEMBER), so `msetw->msetw_rkb` is refused at its
`Borrowed` position. The pinned fixture
`a_writer_base_spelled_through_a_defining_typedef_keeps_w44s_refusal` is the
same call `Safe` when the base is read elsewhere.

## Planned change

A gateway rule (W44 reading of `B->F` through a struct alias): where the shared
reader answers `Opaque` for `B`, `B` is declared exactly once in the function
(formal or local) as exactly `A * B`, every `typedef` declaration of `A` names
one struct `TAG` with exactly one complete, non-union definition (rule 61's
alias table, `struct_alias_tag`), and `F` is a pointer member of `TAG`, the
actual is recognised as the keyword spelling's pointer read. Every W44 premise
after recognition (position, the typed read of the base, the second
obligation) is unchanged. The shared reader's answer and `typed_field_access.rs`
are not changed. Lean `QCore.TypedefAliasActual`, audited, with
`decision-vectors/1` rows.

## Predicted movements (opt-in `current --monkey-linked`, Fluent Bit `046accf6`)

* `rd_kafka_msgset_writer_compress_gzip`, `_snappy`: **Unknown -> Safe**
  (their only remaining leaf is the call's gate refusal per
  CG10-OWNED-OUT-PARAMETER-MEMBER-SLOT; rule 72 reads the out slot). Risk: the
  gzip declaration `int comp_level = msetw->msetw_rktp->rktp_rkt->rkt_conf.compression_level;`
  is a chain through the same alias base; if it was previously hidden behind
  the call's leaf it may surface and keep the row Unknown.
* `rd_kafka_msgset_writer_compress_lz4`: **stays Unknown** most likely: its
  second actual `msetw->msetw_MsgVersion >= 1 ? 1 : 0` is a scalar value read
  by the shared scalar walker (`typed_scalar_value`), which this card does not
  change; the remainder is registered as a follow-up.
* Elsewhere: other bodies in the corpus that hand `X->F` (a pointer member)
  through a formal or local spelled with a defining struct alias to a
  `Borrowed` position may move Unknown -> Safe or re-attribute (the leaf moves
  to the next refusal in the same function). No Safe -> non-Safe move and no
  new Unsafe are expected: the reading only admits an actual whose base then
  meets the same typed-read obligation as a keyword-spelled base.
