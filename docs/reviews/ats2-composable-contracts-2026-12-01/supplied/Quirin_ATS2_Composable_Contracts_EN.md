# Composable contracts for auditing existing C with Quirin

Design review of the supplied Quirin source snapshot, ATS/Postiats 0.4.2 and ATS2-Postiats-contrib 0.1.12 · 1 December 2026

## Decision

Keep Quirin’s generation-indexed custody, return-code partitions, and separate property checkers. Give each admitted C call one checked account of which identity the caller owes on each exit, what the call can change, and which premises justify that conclusion. Reuse that account when a caller stores the result, wraps the call, or moves into a different translation unit. The first priority is an SDS declaration whose accuracy currently depends on callers discarding its result. The first cross-library pilot should then be CFL → CTraces → a span setter.

These are bounded engineering targets. The snapshot already implements portions of this design and has historical corpus evidence for them. This review proposes an extension to the existing implementation and makes no source changes.

## What ATS2 demonstrates

| Example in the attached distribution | What the caller gets | Implication for Quirin |
|---|---|---|
| json-c `json_object_array_put_idx` and `json_object_array_put2_idx` | The base signature returns an integer at most zero. On a negative return the caller holds the original reference. On zero the base has taken it. The wrapper drops that reference on the negative branch, so callers relinquish it on both branches. | Derive a wrapper’s custody result by composing the callee’s return classes with the wrapper’s cleanup. Dropping a reference and transferring it may both end the caller’s duty while having different effects on the object. |
| libc `fdopen` | An indexed result view gives the caller a stream view at the non-null returned address on success or its original descriptor view on failure. | Tie each postcondition to both the observed exit and the identity that entered the call. A pointer or integer result can discriminate different obligations. |
| `array_v_takeout` | From an array view and an in-range index the caller obtains the element view at that exact address and a one-use function that restores the whole view when given the element view back. | A subobject operation needs a way to describe and preserve the rest of the object. Returning a pointer alone omits what access the caller can safely recover later. |

**Fresh checks.** I built the attached ATS compiler and ran two positive callers and four one-change negative controls. ATS accepted the json-c wrapper with cleanup on `err < 0`. Reversing that test failed its integer constraint. Removing the cleanup left a linear reference unconsumed. ATS also accepted taking and restoring the first element of a nonempty array. It rejected taking element `n` from a length-`n` array and applying the restoration function twice. The array test used the supplied prelude directly. The full contributed json-c signature failed to load on an unrelated `vtget0` identifier, so the json-c test used the original type and selected function declarations in isolation.

I also compiled the contributed **C wrapper body** verbatim with GCC and a mock base operation implementing the declared ownership convention. For `INT_MIN`, −17 and −1 it called the base once and dropped the input reference once. For zero it called the base once and performed no wrapper drop. All four runs returned the original status and ended with zero caller-held references. This checks the wrapper against the stated convention. The foreign base function’s actual behavior remains a premise. ATS checks a typed client against its imported signature. Quirin also needs to justify why a given signature applies to already-written C.

*Archive anchors.* ATS core `libats/libc/SATS/stdio.sats:370`, `libats/libc/CATS/stdio.cats:101`, `prelude/SATS/array_prf.sats:99`, `prelude/DATS/array_prf.dats:194`. ATS contrib `contrib/json-c/SATS/mybasis.sats:118`, `contrib/json-c/SATS/json_object.sats:287`, `contrib/json-c/CATS/json.cats:168`. [ATS array proof interface](https://ats-lang.sourceforge.net/LIBRARY/prelude/SATS/DOCUGEN/HTML/array_prf.html)

## What the Quirin sources establish

### 1. A guarded handoff already works at several levels

The `.qv` fixture for `take(p)` specifies consumption on zero and retained custody on nonzero. In native Quirin, `run` moves a `quant variant` receipt, drops an unrelated owner, and passes the receipt to `finish`. Matching the retained arm gives `finish` authority to release the original generation. The implemented source profile supports custody/empty arms with an optional signed code. General protocol-state arms remain proposed.

The C gateway tests expose the difference between having the semantics and recognizing the C that expresses them. Here each row assumes the same `rp_take` contract and the same live `p` on entry.

| Existing-C spelling | Expectation in the attached Rust test |
|---|---|
| `if (rp_take(p) != 0) q_free(p);` | Safe for the custody property |
| `int rc; rc = rp_take(p); if (rc != 0) q_free(p);` | Safe |
| `int rc = rp_take(p); if (rc != 0) q_free(p);` | Refused with `relational-untested` |
| Cleanup on the branch where custody was transferred | Synthetic violation candidate |

The stored-return rewrite looks for an assignment at the start of a statement. A type specifier before the name prevents that match. In a fresh native control, GCC 14.2 generated identical function assembly for the two local-variable forms at both `-O0` and `-O2`. This isolates a source-recognition gap for this fixture. The production audit still has to establish single evaluation and preserve the identity of the stored return across its uses.

A real analogue is `cfl_kvlist_insert_array → ctr_attributes_set_array → ctr_span_set_attribute_array`. CFL’s declaration transfers the supplied value on zero and leaves it with the caller on nonzero. CTraces forwards the integer without changing it. The wrapper’s current summary requires nonnull input, though the base declaration permits nullable input. Separate declarations currently make that summary available to callers in another unit. The historic stage-(a) report recorded nine Unknown → Safe rows across the combined CTraces and cJSON changes. The cJSON `add_item_to_array` declaration supplies an independent control. **Nonzero** transfers custody there, and the declaration carries a list-representation premise.

*Archive anchors.* `compiler/tests/fixtures/quant_variant/{take.qv,delayed.qr,caller.c}`, `docs/QCORE_SPEC_r0_3.md:1428`, `crates/qcore-c-gateway/tests/relational_postconditions.rs:139` and `:205`, `crates/qcore-c-gateway/src/legacy_relational_post.rs:83`, `providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv:413`, `providers/qcore-provider-ctraces/contracts/ctraces/context_lifetime.qv:267`, `providers/qcore-provider-librdkafka/contracts/librdkafka/cjson.qv:282`, `docs/reports/archive/language-and-tooling/callee-retention-class1/README.md:102`.

### 2. Some currently expressible contracts depend on caller context

The CFL `cfl_sds_printf` declaration describes a move through the caller’s string slot and uses `resource_return_none()` for the pointer result. Its covered calls discard that result. The real relation the archive describes is **the result is NULL or equals the string in the slot after the call**. Keeping the result gives another way to name that string. It does not create a second owner.

Quirin’s own regression fixture applies the CFL-shaped declaration to the analogous Fluent Bit function. It expects a custody-Safe row for a caller that retains the result, releases the slot’s string and then reads through the retained name. Another fixture that hands the result back is flagged for a leak. Fluent Bit’s `flb_sds_printf` and `flb_sds_cat_utf8` are deliberately left undeclared because real callers bind the result. This is an accuracy issue in the modeled interface under a changed caller context. There is no upstream Fluent Bit defect finding here.

A short-term repair is to admit the existing slot-mover declaration only at a use that discards the unmodeled pointer result. A complete repair adds a return relation to the **post-call** slot generation. Both names then share one custody obligation and one invalidation event. The independent question of the borrowed variadic tail can be checked separately. The repository already records this work as `CFL-SDS-PRINTF-SLOT-MOVE-FORMS`.

*Archive anchors.* `providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv:650`, `providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv:45`, `crates/qcore-c-gateway/tests/slot_move_interior_borrow/flb_sds_contracts.rs:465`, `docs/reports/flb-sds-realloc-contracts/README.md:53`.

### 3. Some facts compose locally and then stop at an interface

**Transfer between compilation units.** The W4 exporter binds a home body, preprocessing inputs, dialect, contract environment and an independently expected link identity. It requires a base environment without imported summaries and withholds a Safe home row carrying rule-package obligations. The import has no slot for those obligations. Dropping them would silently strengthen the caller’s claim. Extend this particular route first to carry a replayable obligation through one import. Multi-hop support can follow once a caller can replay its complete dependency chain within a stated budget. The existing cross-unit refusal is the correct outcome until that evidence survives transport.

**Combination within one call.** The contract loader rejects retention of one formal beside return-dependent transfer of another. The negative test already expresses both facts. In cJSON’s `add_item_to_object`, the entry flag can affect retention of the key string while the return value governs transfer of the item. Allow that combination only where both guards are understood, every applicable exit is accounted for, and aliasing permits the two effects to coexist. Accepting the clause syntax alone would leave the hard part unresolved.

**Agreement between properties.** Language specification L07.4 says `quant live #B` is backed by `resource_owned(B, nonnull)`. Contract specification C09.3 says an in-force `resource_owned` parameter suffices, and the Rust gate accepts either nullability. Under C04.2, the NULL branch of a nullable owner owes no live resource. Define standalone liveness as unconditional or guarded, then test nullable owners on both branches. An implementation admitting the nullable declaration does not by itself establish a false final dereference verdict. The extent and null routes have their own checks.

*Archive anchors.* `crates/qcore-c-gateway/src/legacy_cross_unit.rs:75` and `:128`, `crates/qcore-c-gateway/tests/cross_unit_summary.rs:92`, `docs/reviews/r0_3/acceptance_matrix.json` entry `ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS`, `crates/qcore-contract/src/contract_loader.rs:3051`, `crates/qcore-contract/tests/retained_by_clause.rs:147`, `providers/qcore-provider-librdkafka/contracts/librdkafka/cjson.qv:276`, `docs/QCORE_SPEC_r0_3.md:1220`, `docs/QCORE_CONTRACT_SPEC_r0_3.md:471` and `:3461`, `crates/qcore-contract/src/deref_parts.rs:388`.

## The component interface to implement

Use a checked relation at a call boundary. The following describes its information content and requires no new user-facing syntax for the first pilot.

| Part | Rule the checker must enforce |
|---|---|
| Inputs and frame | Bind formals to actual places and generations. Record entry requirements, relevant alias relations, effects within the footprint, and which unrelated facts remain valid. A C `resource_borrowed` position alone supplies no lifetime-checked borrow. |
| Per-exit result | For each feasible return class, record the result’s relation to entry or exit identities and every outstanding duty. Keep the return guard paired with those facts at joins. An uncovered exit leaves the larger guarantee unresolved. |
| Composition | At the next call, check its preconditions against each reachable predecessor state. Substitute actual identities once. Separate effects may compose when they agree on shared state or the checker establishes disjointness. Equal live counts cannot substitute for identity agreement. |
| Evidence | Attach the property, source/build identity, callee and contract pins, link assumptions and residual obligations. Distinguish body-derived facts, imported assumptions and runtime observations. At import, replay or explicitly carry each premise. |
| Publication | Preserve partial, per-property evidence even where the containing function remains Unknown. Quirin already joins verdict contributions by row, property, profile and provenance. That report operation cannot establish the intermediate state needed to compose two C calls. |

*Existing building blocks.* `crates/qcore-schemas/src/contract.rs`, `crates/qcore-schemas/src/composition.rs:243` and `:316`, `crates/qcore-c-gateway/src/legacy_relational_forwarding.rs:29`, `crates/qcore-contract/src/contract_inclusion.rs:27`, `docs/QCORE_SPEC_r0_3.md:434`. For semantic changes, the Rust rule and its Lean model should share positive and refusal vectors. The model proof, source extraction and Rust implementation each need their own evidence.

## Acceptance cases for quirin-corpus

| Order | Case | Acceptance criterion |
|---|---|---|
| 1 | CFL and Fluent Bit SDS | Discarded result keeps its bounded behavior. A bound result has a checked post-slot alias or goes Unknown. Releasing the slot invalidates a retained alias. Handing the alias back transfers at most one live duty. Keep status, result nullness and slot ownership distinct. |
| 2 | Direct call, assignment, initialization | The three admitted `rp_take` spellings have equivalent per-exit custody and premises. A reassigned result, a lost correlation, or a guard spanning both classes cannot establish transfer. Independent disjoint work must not alter the result generation. |
| 3 | CFL → CTraces → span setter | Compare direct/inlined, local-wrapper, and cross-unit variants under identical build/link inputs. Carry the wrapper’s actual nonnull requirement and the base declaration’s standing. Withhold or withdraw the caller result on stale home, mismatched link identity, refuted body or a missing premise. Do not widen nullable input until its branch is checked. |
| 4 | cJSON guarded retention and transfer | Reuse the same operation with cJSON’s opposite success polarity. Test key retention and item transfer together for the admitted flag/return combinations. An unresolved flag, missing list premise or unresolved alias conflict blocks the affected claim. |
| Holdout | ChunkIO `cio_chunk_close_stream → cio_chunk_close` | Reuse the certified memory-backed prefix only under its backend and ring assumptions. The archived close covers two of four paths. A ring member, counter decrement or memory-backend certificate cannot discharge the filesystem or unknown-backend path. |

Measure matched postconditions, preserved assumptions, false Safe on invalid controls, correct abstentions, and row transitions at fixed profile/revision. For a wrapper-equivalence test, compatible evidence and the same identity-level duties matter even when both old and new rows say Safe. Report exclusions and all Unknown/Pending rows in their stated populations.

## What was measured

| Evidence | Result and limit |
|---|---|
| Fresh ATS and C checks | Two ATS positives accepted and four mutants rejected with the expected diagnostics. Four native wrapper cases ran against the modeled base. GCC comparison of the two assignment spellings covered `-O0` and `-O2`. |
| Fresh Quirin metadata checks | Reconstructed the 30 dependency edges in the 12-crate load-path manifest. Removing each of the 19 explicit links independently made the checker reject the affected dependency. The other 11 edges are inheritance. This establishes metadata integrity. |
| Fresh pinned-source checks | All 24 shipped ChunkIO fixture files matched manifest hashes. GCC syntax-checked the three pinned units with their recorded macro definitions and include order. The archived lifecycle artifact contains 96 Unknown rows. Two have source-derived prefixes. |
| Published eight-home custody baseline | Analyzer `556460e31`, pinned Fluent Bit `66910c10`, 185 units, 4,834 projected rows of 4,921 inventoried definitions. **1,079 Safe / 0 Pending / 3,745 Unknown / 10 provisional Unsafe.** |
| Later archived integration measurement | Analyzer `2c07390b6`, same 4,834-row corpus. **1,119 Safe / 0 Pending / 3,703 Unknown / 12 provisional Unsafe.** These are historical, property-specific figures. |
| Execution limits | This environment lacked Cargo/Rust, Clang and Lean, the separate full quirin-corpus checkout, and the prepared live-route inputs. The Rust assertions quoted above were inspected. The full gateway, Lean and pinned corpus were not rerun. A targeted 50-test Python selection passed. The broader 74-test attempt had 11 setup errors, and the full provider check stopped on missing Cargo. |

*Measurement sources.* `contract/evaluations/eight-home/{evaluation.json,baseline.json}`, `docs/STATUS.md` under “Measured since the baselines”, `docs/reports/archive/contracts-and-premises/sp1-symbolic-openssl-premises/integration/native-comparison.json.gz`, `docs/reports/w43-chunk-source-profile/{README.md,lifecycle-coverage.json}`, `compiler/tests/fixtures/pinned/fluent-bit/manifest.json`, `providers/{contracts.py,contract-load-path.json,linkage-reliances.json}`. The Quirin ZIP SHA-256 is `d102fb072a23ebfa795904ef12aef91124a1c6eca9a2641cf844f289e60c4515`.
