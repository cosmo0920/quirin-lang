# Supplied review: composable contracts compared with ATS2 (2026-12-01)

This is a declared input, not implementation authority. `supplied/` holds the
review as the user pasted it on 2026-12-01. The review is static against a
Quirin source snapshot (ZIP SHA-256 `d102fb07…4515`). It ran ATS and GCC
checks outside this repository, and no Rust, Clang or Lean.

| File | SHA-256 |
|---|---|
| `supplied/Quirin_ATS2_Composable_Contracts_EN.md` | `0deca5b45887ee4bfdae06c794036921bcc345f53c85b206369c3632a22edb77` |

The ATS/Postiats 0.4.2 and ATS2-Postiats-contrib 0.1.12 distributions it
used are not part of this repository, and this host has no ATS toolchain.
The review's ATS controls are therefore not reproduced here. Cards test
the Quirin side only.

## State of each claim at main e578b8b21 (r107), checked 2026-12-01

| Review item | State at e578b8b21 | Where it is handled |
|---|---|---|
| §2: the SDS printf result is accurate only while callers discard it (acceptance case 1) | Still true at this main. | Queued landings: CFL-SDS-PRINTF-SLOT-MOVE-FORMS (slot-pointee result `resource_return_slot_pointee`, borrowed variadic tail) and SLOT-POINTEE-RESULT-STORED-BACK (`tmp = printf(&s, …); if (!tmp) …; s = tmp;`). Together they are the "complete repair" the review describes. |
| §1: `int rc = rp_take(p); if (rc != 0) …` refused with `relational-untested` (acceptance case 2) | Confirmed: `crates/qcore-c-gateway/tests/relational_postconditions.rs:163` pins the refusal. | Card RELATIONAL-INIT-DECLARATOR. |
| §3: `quant live #B` checked against `resource_owned(B, nonnull)` in L07.4, while C09.3 and the gate accept a nullable owner | Confirmed: the two specifications disagree (`docs/QCORE_SPEC_r0_3.md` §L07.4 row, `docs/QCORE_CONTRACT_SPEC_r0_3.md` C09.3). | Card QUANT-LIVE-NULLABLE-OWNER. |
| §3: the W4 cross-unit import has no slot for rule-package obligations (acceptance case 3: CFL → CTraces → span setter) | Open, as ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS. The refusal is the correct fail-closed outcome. | Card CROSS-UNIT-OBLIGATION-CARRY. |
| §3: the loader rejects retention of one formal beside return-dependent transfer of another (acceptance case 4: cJSON `add_item_to_object`) | Open. | Second wave, after the first-wave cards land. |
| The component interface (one checked per-exit account per call boundary) and the acceptance measurement | Partly present as separate building blocks. | Card CALL-BOUNDARY-RELATION-DESIGN (specification and gap map, no code). |
| ChunkIO `cio_chunk_close_stream → cio_chunk_close` holdout | Open. | Later, after cross-unit carry and the cJSON combination. |
