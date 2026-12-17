# FQ-64 prediction

Written after the implementation commit (`e4fdd84d7`) and before any route
measurement. The card changes the null property's evidence and run fold
only; custody reads neither, so no custody row moves on any route.

Null property, pinned corpus (66910c10, librdkafka 2.15.0 is the only
library with rule 14t declarations: `rd_kafka_toppar_s.rktp_rkt`,
`rd_kafka_topic_s.rkt_rk`, `.rkt_topic`, `rd_kafka_cgrp_s.rkcg_rk`,
`rd_kafka_transport_s.rktrans_rkb`). A source read of
`lib/librdkafka-2.15.0/src/*.c` finds no struct assignment of, and no
`memset`/`memcpy`/`memmove`/`bzero` into, an object of those types (the
`memcpy(rkt->rkt_magic, ...)` sites write a member array, and the
`rd_kafka_broker_t` locals are initializer lists, exempt for rule 14x).
So: no declared member records a whole-object store, nothing is withdrawn,
every `member_declarations` and `stable_declarations` record keeps its
bytes, and no null row moves. The one expected difference is the new fold
section `untyped_whole_object_writes`: fills and copies through `void *`
or character pointers in the librdkafka units (which complete the
declared records through `rdkafka_int.h`) and in the Fluent Bit units that
complete `flb_{input,output,filter,processor}_instance` (rule 14x's stable
`p`), expected in the hundreds.

```measure-prediction
route corpus
none
```
